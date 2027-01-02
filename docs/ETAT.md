# État de titiforge — ce qui est mesuré, ce qui est vérifié, ce qui manque

Une page, tenue à jour. `RESULTATS.md` garde le détail chronologique et le
raisonnement ; celle-ci donne les chiffres et **la commande qui les rejoue**.

Un chiffre sans sa commande n'est pas une mesure, c'est une affirmation.

Machine de référence : Intel Xeon 2,10 GHz, **4 cœurs**, 15 Go, Linux.

**Les temps ABSOLUS dérivent avec la charge de la machine** — mesuré le même
jour, à code identique, un facteur **2,4** entre deux séances sur les six
scénarios d'étages à la fois. Seule une comparaison A/B dans la MÊME séance
prouve quelque chose ; c'est le seuil de 25 % du dépôt, en plus brutal que
prévu.
Adaptateur graphique : **llvmpipe** (rastériseur LOGICIEL) — les temps de rendu
n'y valent rien, **les comptes si**.

---

## En un coup d'œil

| | |
|---|---:|
| Tests | **2744**, zéro échec |
| `cargo clippy --all-targets` | propre |
| Crates finis | tf-nbt · tf-anvil · tf-world · tf-blocks · tf-ops · tf-formats · tf-mesh · tf-assets · tf-render |
| Crates commencés | **tf-app** — la coque : fenêtre `winit`, interface `egui`, et le même rendu hors écran |
| Vraies saves vérifiées | 2 — Minefield 1.18, vanilla 1.20.1 |
| Blocs réellement réécrits puis annulés au bit près | **606 M** |
| Coût du suivi des block entities sur le balayage | **nul** (6,04 ms contre 6,07, médiane de 3) |
| Appels de dessin, quelle que soit la scène | **2** — **4** quand elle porte de l'eau ou de la lave |
| Éditer 3 blocs sur 256 chunks bâtis | **80 → 27 ms** (atlas, arène, modèles) |
| Résident par région bâtie | **186 Mo** — 2 Go n'en tiennent que **11** |
| Charger une région bâtie | **361 ms**, soit 45 images à 8 ms (908 avant l'audit) |

---

## 1. Les tests

```bash
cargo test --workspace
```

2744 tests, répartis par ce qu’ils PROUVENT :

| Famille | Tests | Ce qu'elle tient |
|---|---:|---|
| `tf-nbt` reader/writer | 31 | longueurs signées, profondeur, charges forgées ; et que les primitifs des formats d'échange — shorts, longs, flottants par leurs BITS, tableaux — se relisent à l'identique |
| `tf-anvil` region/section/lossless/versions/external/robustesse | 113 | round-trip octet pour octet, 1.13→1.21, `.mcc` ; que les DEUX dispositions se font rééclairer par le jeu (`isLightOn`, `Heightmaps`, à la racine comme sous `Level`) ; qu'un emplacement qui pointe hors du fichier est laissé vide ET COMPTÉ ; que le pack par largeur rend les octets du producteur indépendant aux seize largeurs, troncature comprise ; et l'étage COMPLÉMENT : ce que sa règle refuse — homogène, à cheval, tableau court, largeur fausse, palette sans place — reste INTACT, rien à changer n'est pas un refus, ce que la règle accepte l'exécution le fait à chaque largeur et à ses deux bouts, le compte va jusqu'au dernier long et pas au-delà, un doublon seulement pour une entrée des deux côtés, et une palette pleine de 4 096 entrées ne prend pas d'indice 4 096 ; que compter sur les MOTS PACKÉS rend le compte d'un dépack à chaque largeur — tableau tronqué, packing à cheval dont la longueur ment, section sans tableau comprises — ; que lire plusieurs cases d'un coup rend ce que `get` rend, défaut compris ; et qu'une entrée de palette retrouvée par ses OCTETS est l'état que son analyse donne, propriétés écrites dans un autre ordre comprises |
| `tf-anvil` biomes | 11 | la SECONDE palette : liste de chaînes, 64 cellules, pas de plancher à 4 bits |
| `tf-anvil` entites | 14 | les block entities : repérage, déplacement, disposition `Level` ; et qu'une block entity faite de ses seuls octets — la forme d'un fichier d'échange — se situe pareil, et refuse des octets en trop |
| `tf-anvil` mobiles | 8 | le balayage des chunks d'ENTITÉS face au fichier : un champ de la mauvaise forme n'est pas relevé et ressort tel quel, une chaîne de passagers forgée est refusée sans déborder la pile, un chunk tronqué ne fait jamais paniquer, un souvenir qui n'a pas EXACTEMENT la forme d'une position n'en est pas une, et un chunk neuf se relit par le décodeur GELÉ ; et qu'une entité faite de ses seuls octets se situe comme dans un chunk |
| `tf-anvil` statut | 2 | qu'un chunk que le jeu n'a pas fini de GÉNÉRER se reconnaît à la racine (1.18+) comme sous `Level` (1.13–1.17) ; et que la liste ne nomme que ce qu'on SAIT incomplet — `full`, `fullchunk`, `postprocessed` et un statut inconnu restent finis |
| `tf-anvil` vide | 3 | le chunk VIDE qu'un monde vide permet de créer, relu par le décodeur GELÉ : fini, à sa place, vingt-quatre sections d'air du biome du monde, sans lumière ni cartes de hauteur — le jeu les refait ; balayé par le moteur comme un chunk fini ; et rien avant 1.18, faute d'avoir relu ce format |
| `tf-anvil` croisement | 2 | un `.mca` écrit par un **producteur tiers** (le moteur JS) |
| `tf-world` journal/staging/residency/coords/source/lecture | 152 | annuler ↔ refaire sur le CONTENU, division plancher, emprise bornée ; les FICHIERS DU MONDE qui ne sont pas des régions — la copie d'abord, la save sinon, écrits APRÈS la sauvegarde et jamais sur un refus, un document vidé retiré de la save, un temporaire d'écriture qui n'en est pas un — et leur correctif de journal, resserré, gardé par son empreinte, ENVELOPPÉ pour qu'une version antérieure le saute ; et qu'une entrée porte de quoi se REJOUER ; la table de vérité à trois empreintes de la copie de travail — qu'écrire par-dessus une partie jouée est refusé AVANT la sauvegarde, qu'une région déjà écrite ne se réécrit pas, qu'une région périmée n'écrit ni elle ni ses charges déportées, qu'une région recompressée est à jour, et que bases et pierres tombales survivent à une reprise — une table abîmée, elle, fait douter plutôt que croire ; et que la lecture d'AFFICHAGE résout un chunk déporté en `.mcc` comme les opérations — il s'y disait « illisible » —, et que chaque illisible dit POURQUOI : `.mcc` introuvable, compression inconnue, en-tête qui pointe hors du fichier ; les raisons plafonnées, le compte non ; et qu'un chunk à mi-génération n'est pas affiché — compté à part, pas parmi les illisibles ; que la lecture PARALLÈLE rend la lecture séquentielle au bit près — sections, ordre, numéros d'état, biomes, bilan —, sur du terrain et du bâti coupés de biais, avec et sans filtre de chunks ; et qu'un `.mca` rangé sous le nom d'un autre garde ses chunks à la place que dit leur CONTENU |
| `tf-world` session | 21 | la SÉANCE sur de vrais dossiers : le travail et l'annulation survivent à la fermeture, une séance sans travail s'efface — mais pas une qui n'a que son DOCUMENT en attente, et la reprise le dit, en COMPTANT les documents du monde —, le va-et-vient avec le jeu ne fait aucun conflit, une partie jouée sur le travail met la séance de côté INTACTE (deux fois de suite sans s'écraser), deux fenêtres sur un monde sont refusées, un journal tronqué est coupé AVANT qu'on y ajoute, une action interrompue se dit une fois, le plafond élague ET rétrécit le fichier ; et qu'une variable d'environnement VIDE vaut absente — prise au mot, elle rangeait les séances dans un chemin relatif ; et qu'une séance sur un monde VIDE le sait — neuve, reprise, et repartie de la save après une mise de côté |
| `tf-world` niveau | 13 | `level.dat` : le nom, le point d'apparition, le joueur et la version du jeu (`DataVersion`) se lisent À TRAVERS ce qu'on saute (réglages de génération, inventaire) ; un joueur dans le Nether fait ouvrir au point d'apparition ; une position qui n'est pas un nombre est ignorée ; aucune troncature ne fait paniquer ni ne rend un point à moitié lu ; et les saves d'une installation se listent de la plus récemment jouée à la plus ancienne, sous le nom du JEU ; et les réglages de GÉNÉRATION : un plat dont toutes les couches sont de l'air est un monde VIDE — le préréglage « The Void » — avec son biome, les plaines s'il n'en dit rien ; un plat « Classique », un monde de bruit ou une save sans `DataVersion` ne le sont pas ; et la copie de travail ne le dit que de la surface |
| `tf-blocks` regles | 21 | lois du groupe, et le contrôle de FORME indépendant |
| `tf-ops` etages/edition/presse/tirage + 3 unitaires | 86 | qu'un Ctrl+Z défait les chunks ET le document d'une même entrée, qu'un document qui diverge n'écrit aucune région, et qu'une correction d'un genre inconnu fait refuser l'entrée ENTIÈRE ; qu'une édition fait rééclairer SES chunks par le jeu et laisse les autres octet pour octet — et qu'un biome, lui, ne fait rien rééclairer ; les trois étages, la jonction rapport → journal, le presse-papiers, le hachage par plan ; et qu'une sélection démesurée est REFUSÉE ou raccourcie, jamais tentée ; et que les chunks JAMAIS GÉNÉRÉS de la zone se comptent — au bord de la carte, pour une région entière absente, et exactement sur une sélection démesurée dont on ne visite que les régions présentes ; qu'un chunk à mi-génération ne s'écrit pas — intact octet pour octet, compté absent — et se copie comme de l'air ; qu'une VISÉE ne change que ce qu'on décode — le monde écrit est le même avec et sans elle —, qu'un collage ne décode que les chunks où il écrit, et qu'une région où elle ne nomme aucun chunk n'est pas même ouverte ; que le COMPLÉMENT rend le monde du chemin lent sur trois mille sections tirées au hasard — palettes de 2 à 100 entrées, cibles dans la palette ou non, sélections qui manquent la section —, que le verdict EST l'étage pris, qu'il ne salit pas une section où rien ne change, qu'une palette pleine retombe à l'étage bloc, que ce qui vaut déjà la cible ne compte pas comme un doublon, et qu'une sélection décalée d'un bloc s'écrit et se RELIT de bout en bout, case par case, compte compris ; et que le tirage pondéré est FIGÉ — croisé à la formule d'avant, point par point, puis à une empreinte |
| `tf-ops` coffres | 11 | copier → tourner → coller emporte le contenu des coffres |
| `tf-ops` tout_ou_rien | 7 | qu'une opération qui ÉCHOUE en route ne laisse rien : un `//set` dont la seconde région refuse défait la première, et l'action d'avant sur les mêmes chunks se défait encore ; un `//move` dont la copie — ou les entités — refusent ne perd pas le build ; un `//stack` défait ses copies d'avant ; un collage dont les entités refusent défait ses blocs ; des points d'intérêt qui refusent après les blocs les font défaire ; et un échec qu'on ne peut pas défaire se DIT. La panne est provoquée, dossier par dossier (`MemorySource::tomber_en_panne`) |
| `tf-ops` composant | 22 | les COMPOSANTS : vingt instances dans les six orientations suivent leur définition case par case, et UN Ctrl+Z rend l'ancienne partout et dans le document ; qu'une mise à jour n'écrit que ce qui change — un coffre rempli dans une instance le reste, une retouche survit hors du changement, même sur un bloc orienté d'une instance tournée — et ne relit qu'une section sous chaque instance quand seul le sommet d'un mât change (compté) ; que toutes les dimensions suivent ; qu'une maison intacte ne se croit pas changée, d'où qu'on la copie ; qu'une action qui échoue en route DÉFAIT ce qu'elle avait écrit, que le terrain se vérifie sous toutes les instances avant la première écriture, et qu'un échec qu'on ne peut défaire se dit ; qu'aucune block entity ne se pose sur de l'air ; qu'un composant trop grand pour être RELU est refusé à la création ; et que le document se relit à l'identique et refuse — jamais en rendant un document vide — ce qu'il ne comprend pas |
| `tf-ops` mobiles | 36 | les ENTITÉS suivent les builds, relues par le décodeur GELÉ : une copie a de nouveaux UUID et laisse l'original octet pour octet, un déplacement garde les siens et ne laisse rien derrière ; un cadre de façade suit le mur qui le porte, pas la case où il flotte ; un lit suit, un poste de travail resté dans l'autre bâtiment non, un souvenir d'une autre dimension non plus ; une laisse suit la COPIE du marchand ; deux collages identiques ne doublent rien ; sans terrain ou dans un chunk d'une autre version, l'entité reste à sa place et le rapport le dit ; annuler efface un chunk créé et traverse un chunk déporté (`.mcc`) ; et les règles pures — un tableau couvre les mêmes cases, un cadre reste accroché à son bloc, l'objet d'un cadre suit les matrices du RENDU du jeu, et la case d'accroche se RETROUVE depuis la position pour chaque face et chaque parité de tableau ; et qu'une copie vers des chunks à mi-génération ne pose pas ses entités, par la règle de la garde du `//move` ; et que dans un monde VIDE, une copie vers le vide pose ses entités ; et qu'une rotation SUR PLACE garde les UUID et pose dans la boîte d'ARRIVÉE — celle d'une boîte longue n'a pas le même coin —, qu'une copie d'une forme libre n'emporte que les entités de ses cases, et qu'un miroir annonce ce qu'il APPROCHE, sur place comme en copie |
| `tf-formats` aller_retour | 9 | chaque format rend ce qu'il a reçu, relu avec un interner NEUF ; l'écriture est déterministe ; et chaque fichier écrit est relu par le décodeur GELÉ et confronté à ce qu'attend l'outil d'origine — le repère de WorldEdit 7.2 et 7.3, les indices À CHEVAL de Litematica relus par son `getAt` porté ligne à ligne, la liste de blocs du jeu |
| `tf-formats` outils | 5 | les fichiers tels que WorldEdit, Litematica et le jeu les ÉCRIVENT, construits par un écrivain d'arbre indépendant : un coin loin de l'origine et des entités absolues, des propriétés dans le désordre, des varints de deux octets, trois régions dont une de taille NÉGATIVE et une qui en recouvre une autre, un passager dans le repère du monde, des cases vides, des variantes ; et une entité accrochée de mod, traduite ou nommée |
| `tf-formats` robustesse | 14 | aucun fichier tronqué — à CHAQUE longueur — ni corrompu (6 000 essais) ne fait paniquer ; une boîte géante est refusée AVANT d'allouer, y compris par deux régions minuscules très éloignées ; un fichier incohérent est refusé plutôt que deviné ; les formats d'avant 1.13 sont NOMMÉS |
| `tf-formats` bout_en_bout | 1 | copier, exporter, réimporter, COLLER — et obtenir, relu par le décodeur gelé, le monde qu'un collage direct aurait donné, coffres, entités et lit du villageois compris |
| `tf-formats` unitaires | 5 | une bombe gzip s'arrête au plafond, les varints, les clés d'état écrites par WorldEdit, et le rangement à cheval de 2 à 32 bits |
| `tf-ops` poi | 6 | qu'une édition fait relire au jeu les POINTS D'INTÉRÊT de ses chunks — toutes leurs sections, et rien d'autre, pas même un `Valid` de mod glissé dans un enregistrement ; qu'un biome n'en fait relire aucun (sur un terrain qui PORTE des biomes, sans quoi le test ne prouvait rien) ; qu'une section déjà invalide ne salit rien ; et qu'annuler rend la table d'origine |
| `tf-ops` deplacer | 10 | `//move` et `//stack`, et l'annulation d'une opération à PLUSIEURS passes ; qu'un `//move` vers du terrain jamais généré est REFUSÉ avant d'effacer quoi que ce soit — un chunk à charge vide compte comme absent, un chunk à mi-génération aussi — mais qu'un extrait bordé d'air peut déborder sur du vide |
| `tf-ops` vide | 8 | le monde VIDE : une opération y CRÉE les chunks qui manquent, relus par le décodeur gelé ; annuler rend l'ABSENCE — la région créée disparaît et la copie redevient propre ; rien d'écrit, rien de créé ; un chunk à mi-génération y est remplacé, et l'annulation le rend intact ; le plafond de création est exact, et ne vaut ni pour les entités, ni pour le Nether, ni avant 1.18 ; un monde qui a du terrain ne crée jamais ; et un `//move` vers le vide passe ; et un `//move` CLAIRSEMÉ se garde sur ce qu'il écrit, pas sur sa boîte : deux pierres aux coins d'une boîte au-delà du plafond de création passent |
| `tf-ops` biome | 10 | `//setbiome`, et que sa grille est de 4 blocs et pas d'un |
| `tf-ops` lissage_formes | 54 | le LISSAGE EN FORMES : les noms où chercher une forme, la plus proche en huitièmes puis la moins pleine, la hauteur qu'une forme donne, l'occupation visée au quart près en négatif aussi, les quarts d'une colonne (9, 3, 3, 1) et la voisine sans sol ; la famille de la pierre du serveur — vingt et une formes, ni surplomb, ni forme tournante, ni `center_axis_*`, ni forme qui ne dessine rien —, chaque interrupteur qui retire ses formes, ce que le pack n'a pas NOMMÉ, une matière qui ne remplit pas sa case refusée en la nommant ; sur un monde : une falaise couverte de dalles et d'escaliers qui montent, rien hors de la sélection ni des bornes, le compte exact ; chaque escalier à la forme que le jeu lui RECALCULERAIT, croisé à une transcription indépendante sur un terrain de plots où les quatre marches tournantes apparaissent ; l'escalier vertical droit, et toutes les formes qui servent sur des pentes raides ; relisser qui ne fait pas monter ; du plat qui reste plat ; une grotte jamais comblée, la terre coupée prend une forme, jamais le bloc plein ; une forme qui borne l'écriture ; un état qui ne remplit rien n'est pas du sol ; une forme en surplomb qui ne fait pas combler sa grotte, un habillage empilé que la surface recouvre et qui redevient plein jusqu'en bas ; le bord recalculé à part contre le monde du dehors ; sans pack, refus ; et, avec `TF_PACK`, le pack des tests croisé au vrai codex, forme pour forme et dans l'ordre ; le RELIEF EN FORMES : une rampe douce suit la rampe exacte à la demi-case, en dalles, sans marche d'un bloc — la pente ordinaire monte par blocs —, une rampe à 45° s'habille d'escaliers qui montent vers l'est de la forme que le jeu leur donnerait, une butte atténuée est la surface que le calcul PUR vise à moins d'une demi-case, sans surplomb, un cône de même, un relief qui ne change rien ne parcourt aucune section, une colonne qui dépasse la sélection reste entière, un trait de pinceau monte AU-DESSUS de ses propres cases, un habillage empilé que le relief recouvre redevient plein, la berge d'un ravin ne se creuse pas, contre un mur la colonne ne grimpe pas, au-dessus de zéro il monte aussi, éteint c'est le relief d'avant ; POSER EN FORMES : un ruban en pente se pose en dalles sans marche, rien d'écrit hors du ruban et de la case d'au-dessus, une boîte n'a rien à habiller, « garder » ne remplit que l'air, sans pack rien ne part; TOUTES LES ORIENTATIONS : une boule au huitième près s'habille à trois huitièmes au plus de ce qu'elle remplit sans en perdre un, dalles du haut et escaliers retournés compris, chaque escalier à la forme du jeu ; les huitièmes suivent la symétrie — hors de la diagonale aussi — et l'union les réunit ; une case que rien ne couvre prend le plein, un huitième seul un quart ; la famille figée redonne celle du pack pour chacune des 32 demandes ; le TOIT EN FORMES : escaliers stables à 45°, dalles alternées à la pente 1, raide sans fente, pignons sous le toit, bornes, contient et emprise croisés au rendu à toute pente, ÉTANCHE à toute forme et pente, les coins d'arêtier en escaliers en coin ; le document en version 4 relu au bit près, tronqué ou forgé refusé ; et avec `TF_PACK`, sur le codex du serveur |
| `tf-ops` garde_forme | 15 | PEINDRE EN GARDANT LA FORME : la forme se lit sur le nom, le suffixe le plus long d'abord ; une forme garde ses propriétés par la règle de « Remplacer en gardant l'état » et prend la matière, un bloc plein prend la matière ; ce que la matière n'a pas — ou qui ne remplirait pas les MÊMES huitièmes, la dalle verticale devant une dalle du jeu — reste et se nomme ; l'occupation se lit sur les propriétés que le pack CITE, union des parties d'un multipart ; chaque peintre a l'interrupteur, éteint par défaut, même masque et même motif allumé ; le pack n'est attendu que s'il sert ; le monde peint est la règle pure case par case pour les quatre peintres, compte compris ; une section d'un bloc se repeint par sa PALETTE ; une section d'un seul escalier se compte entière ; une bordure sans rien à peindre n'écrit rien, pas même sa palette ; la forme libre borne ; sans pack, refus |
| `tf-ops` relief | 11 | la carte de hauteurs, et l'unité qui traverse la frontière ; et un lissage dans une FORME n'écrit que dans la forme, en y écrivant exactement ce que le lissage entier y aurait écrit — croisé case par case, par l'exécuteur |
| `tf-ops` terrassement | 41 | le RELIEF : la distance au bord est EXACTE — croisée à la recherche exhaustive sur des emprises tirées au hasard —, le poids passe de 0 au bord à 1 au cœur selon le profil, sur la part que dit l'atténuation ; la rampe est exacte en entiers, à ses bouts comme en travers, et le cône tourne autour du départ ; niveler, remblayer, araser ne vont que dans leur sens ; et sur un monde : la surface monte et descend avec sa PEAU — la fleur reste au sommet, la terre remplit, l'air de grotte n'est pas une peau —, une colonne dont le sol dépasse la sélection n'est pas touchée, une colonne sans sol ne se remplit pas, rien ne s'écrit quand rien ne change, le compte et les bornes sont ceux des cases changées, et le relief s'annule et se refait à l'octet |
| `tf-ops` naturaliser | 11 | la portée `Colonne`, et qu'une colonne n'a qu'UNE surface |
| `tf-ops` forme | 16 | le verdict par section d'une forme, croisé aux 4 096 cases |
| `tf-ops` ensemble | 16 | les ENSEMBLES de cases : appartenance, compte, union, différence et intersection contre une référence ; la couverture croisée aux 4 096 cases, et une section pleine À UNE CASE PRÈS qui reste partielle ; les bornes des cases et non des sections ; le contour — arêtes fusionnées, jugées une fois, plafonnées — contre l'énumération brute ; et un plan qui n'écrit que ses cases, relu |
| `tf-ops` renommer | 17 | REMPLACER PAR NOM en gardant l'état : la règle pure propriété par propriété — un escalier garde orientation et eau, devenu planche il perd sa forme, une valeur que l'arrivant ne connaît pas retombe au défaut, le départ FILTRE et l'arrivée IMPOSE, sans pack rien n'est jeté —, l'ESSENCE lue dans un exemple (mots communs en tête ET en queue, un ajout refusé), remplacée par MOTS (`cloak` n'est pas du chêne), d'un bloc pour `dark_oak`, l'espace de noms gardé, et ce que le pack ne connaît pas NOMMÉ ; puis sur un vrai monde, croisé CASE PAR CASE à la règle : l'étage palette seul sur une sélection alignée, l'étage bloc sur une bordure, une forme — et un damier qui remplit sa section reste à l'étage bloc ; le compte annoncé est le compte réel, la portée est celle de la forme ; sans pack l'essence refuse sans rien écrire ; un renommage garde le coffre qu'un `//replace` écrase ; et « rien rendu » laisse la section intacte |
| `tf-ops` forme_libre | 10 | les FORMES LIBRES : copier, déplacer et effacer une forme ne touchent que ses cases — ce qui est hors d'elle n'est ni copié, ni effacé, ni écrit à l'arrivée — et coffres comme entités ne suivent que si leur case est DANS la forme ; un coffre hors forme n'est pas compté dans l'extrait ; `copier-vers` — Ctrl+J — ne pose que la forme, son air compris s'il le faut, son dehors jamais ; et ce dehors, qui voyage MARQUÉ, ne se compte pas parmi les états que la règle de rotation ignore |
| `tf-ops` trace | 24 | le PINCEAU, le MUR et la DALLE : chaque pointe suit sa définition case par case, une ligne 3D et une ligne au sol exactes et reliées par les faces, un trait qui relie ses positions mais pas les sauts et ne dépasse jamais son plafond ; l'emprise d'un mur est l'union de ses carrés, étanche en biais ; une dalle est l'intérieur EXACT du polygone plus son contour, et un mur se pose dessus sans fente ; le coût se dit AVANT de construire, et un tracé démesuré est refusé avant de réserver ; les POTEAUX d'un cadre tombent aux angles, aux bouts et tous les *n* blocs ; et « cette case est-elle dans le tracé ? » se répond sans rien construire, croisé à ce que la construction pose sur 120 tracés tirés au hasard |
| `tf-ops` prisme | 7 | le PRISME, une face tracée étirée sur des couches : son repère de plan est une bijection qui dit ce qu'il promet (sur un plan vertical, `v` est la hauteur) ; debout il est EXACTEMENT la dalle, couché il est le prisme debout aux axes renommés, ni plus ni moins ; son coût — octets, cases, boîte — se dit avant de construire et vaut celui de l'ensemble construit, sur les trois axes, à cheval sur les sections et sous zéro ; appartenir se dit sans construire ; la hauteur du monde rogne ses couches debout et ses rangées couché ; démesuré, il se refuse AVANT de réserver |
| `tf-ops` figure | 28 | les FIGURES, rendues en polygone rectiligne : un cercle est le disque de WorldEdit (d² ≤ r² + r) case pour case, du rayon 0 au rayon 48 et hors de l'origine — la case à r du centre le long d'un axe est SUR l'anneau ; une ellipse est le cylindre de l'outil Forme sur ses 441 boîtes de 1 × 1 à 21 × 21, coins dans n'importe quel ordre, une arène plate garde les POINTES de ses flancs, et carrée d'un côté impair elle est le cercle ; un point reste un point, une boîte d'une case de large un segment ; pour chacune, la dalle redonne EXACTEMENT ses cases, l'anneau fermé d'un mur d'une case son bord en 8-voisinage, et aucune rangée ne porte plus de quatre sommets ; un polygone régulier — de 3 à 12 côtés dans toutes ses orientations, jusqu'à 64 — contient ce qu'une voie indépendante en flottants dit nettement dedans et rien de nettement dehors ; le losange est |x| + |z| ≤ r et le carré 2x² ≤ r² au bloc près ; un octogone est le même par les huit symétries du carré ; sans souris, un côté face au nord et un dessin symétrique est-ouest ; le premier sommet tombe où le pas le met, le pas compte modulo un tour, jusqu'aux bouts des entiers ; une figure ne dépend pas de l'endroit, jusqu'au bord du monde ; les côtés se ramènent à 3..64 ; la plus grande figure — le losange de rayon 500 et ses 4 000 sommets compris — tient dans un élément, et un bloc de plus se refuse en NOMMANT sa largeur et le plafond ; la souris oriente le polygone vers l'orientation symétrique la plus proche — un nombre pair de côtés, un sommet ou un côté face à l'axe, jamais entre les deux —, et pile sur une diagonale l'égalité va au plus PETIT pas, recalculé par l'écart d'angle plutôt que par le produit scalaire ; le pas se compte avec le nombre de côtés ramené comme celui du polygone qu'il oriente ; au bord des entiers, une figure s'écrase contre le bord au lieu de repasser de l'autre côté de l'espace ; l'ARC est l'anneau du cercle dans l'angle — croisé à une définition en flottants, bords compris —, en polyligne qu'un mur d'une case couvre chaque case une fois et qui ne prend un sommet que là où elle tourne ; deux arcs complémentaires refont l'anneau, un arc est symétrique par son milieu et tourne d'un quart avec sa direction, qui se compte modulo un tour sans boucle ni débordement ; tourné vers un axe, le SECTEUR est exact pour tout angle, et le demi-disque, le quart et les trois quarts le sont dans les huit directions ; vers une diagonale, il tient dans le disque, porte son arc, ne s'écarte de l'angle que d'une demi-case et n'a aucun sommet de trop ; d'une seule case, il est son rayon des deux côtés ; la souris choisit la direction la plus proche, croisée à `atan2` sur 6 560 points et jusqu'aux bouts des entiers ; zéro degré en vaut un, et 359 n'est pas 358 ; que les SOMMETS d'un polygone — ce que Suivre parcourt — sont ceux de la géométrie, dans l'ordre du tour, chacun à un demi-bloc au plus par axe du sommet exact, et qu'un polygone tourné vers un axe garde le miroir de cet axe au bloc près : une tour à pans ne penche pas |
| `tf-ops` suivre | 51 | SUIVRE : la distance au tracé — l'écart en travers le long d'un tronçon, des coins carrés à un rectangle, arrondis au-delà de 120°, une case qui reste de son côté au coin d'un virage serré —, croisée à une référence en flottants sur 200 polylignes tirées au hasard, et ce que départager sur l'ARRONDI changerait de côté, mesuré ; un cercle qui est la révolution, l'arc coupé là où s'arrête son mur, l'ellipse en couches — la plus petite qui contient la case, la zéro qui est la figure, la carrée impaire qui est le cercle ; la bande d'une tuile qui est EXACTEMENT la recherche directe, le plafond compté au plus juste, une polyligne qui ne parcourt que ses rangées, un tracé sans deux points qui n'a de distance nulle part ; une directrice qui se relit et se normalise une fois pour toutes, dit la syntaxe attendue, refuse ce qui n'a pas de sens et se reflète en symétrie ; et l'opération : suivre un cercle est une révolution, un rempart suit un rectangle avec des coins carrés, les bouts d'un tracé ouvert sont francs, un profil que le tracé ne longe pas se refuse et un profil vide ne fait rien, un tracé démesuré se refuse avant de parcourir sa bande et un profil trop haut avant d'écrire, une région qui refuse défait celles d'avant, une région que la bande frôle ne s'ouvre pas, les coffres suivent le tracé et se comptent sur toutes les régions, et une ellipse pose les gradins d'une arène ; et le tracé qui MONTE : une rampe monte le long de chaque tronçon — sa hauteur croisée aux flottants sur deux cents polylignes, distance et normale comprises —, un coin et un palier prennent la hauteur de leurs points, un point sans hauteur garde celle du précédent ; un colimaçon monte d'une marche par seuil — croisé à `atan2` —, sur un seuil la marche commence, un arc monte d'un bout à l'autre, le champ dit ses hauteurs et ses tours ; un tracé qui monte se lit, s'écrit et se normalise, le normaliseur refuse ce qui ne monte pas, une hélice réfléchie monte en miroir ; sur un monde, une rampe pose le profil de plus en plus haut ou de plus en plus bas, un colimaçon fait ses tours, l'air d'un tour ne mange pas le bloc d'un autre, ce qui sort du monde est rogné, un colimaçon trop haut se refuse avant d'écrire, les coffres montent avec le profil et deux coffres ne partagent jamais une case |
| `tf-ops` degrade | 22 | le DÉGRADÉ : net coupe au bord de chaque bande, chaque bloc couvre sa part à poids égaux, le linéaire monte en ligne droite d'un centre à l'autre et le doux suit sa courbe en S — exacte aux points qui comptent ; la sphère ne dépend que de la distance ; départ et arrivée tiennent leurs blocs ; le tirage est rejouable et ne bouge que le tramage, sans recopier un mélange de la même graine ; une largeur nulle disparaît ; ce que l'arithmétique ne tiendrait pas est refusé et NOMMÉ, et aux plafonds — coordonnées extrêmes d'un `i32` comprises — rien ne déborde ; sans bloc il ne touche à rien ; les graduations tombent sur les changements de bloc ; il se simplifie comme un mélange ; l'étage bloc rend ce que rend le chemin lent, compte exact ; les choix se tapent sans accent, chaque forme et chaque passage ont leur mot ; et sur un monde, le bâti prend le dégradé et l'air reste ; et à largeurs INÉGALES chaque bloc garde sa part, pour chaque passage — le passage est centré sur le BORD de deux bandes, sur la moitié de la plus étroite —, le linéaire et le doux y suivant leur profil exact ; et qu'une section dans une bande PURE prend l'étage section, palette ou complément en rendant le chemin lent case par case, compte compris — mille deux cents dégradés tirés au hasard, la moitié des sections le long de l'axe, et chaque étage doit servir |
| `tf-ops` bruit + 3 unitaires | 28 | le BRUIT : le perlin s'annule sur les nœuds du réseau et ne saute pas, sa moyenne est nulle, à plat comme en volume ; chaque case du réseau porte son germe et les fissures sont à égale distance de deux germes ; le blanc est une valeur par case du réseau, des pavés de l'échelle et de la hauteur ; la répartition mesurée est celle du champ ; en net chaque bloc couvre SA PART quel que soit le bruit, à 2 % près, et tramé aussi ; les blocs suivent l'ordre du champ, la bande nette est celle du passage net, et le tramage mélange les cases d'un même niveau ; plus l'échelle grandit plus les voisines se ressemblent ; le premier bloc des cellules tient leur cœur ; l'étirement allonge les motifs en hauteur ; la graine et le NUMÉRO DE MOTIF changent le motif, pas les parts — et le motif 0 est le champ d'avant, au bit près ; les veines sont le perlin plié APRÈS la somme des octaves ; un gain nul ne garde que la première octave ; ce qui sort des bornes est refusé et NOMMÉ, et aux plafonds rien ne déborde ; il se simplifie comme un mélange, l'étage bloc rend ce que rend le chemin lent, chaque genre a son mot, les paramètres arrivent au champ, et sur un monde le bâti prend le bruit et l'air reste ; les empreintes de chaque genre et d'un motif numéroté sont FIGÉES ; et l'index du rang rend la dichotomie au bit près sur six répartitions faites pour le prendre en défaut — et part de PRÈS : un quart de pas en moyenne, deux au pire ; et qu'au-delà du plus haut quantile mesuré le niveau reste le DERNIER de la rampe |
| `tf-ops` elements | 48 | les murs et dalles TYPÉS : un cadre et son remplissage pavent le mur sans se chevaucher ; changer le type redessine TOUTES ses instances, dans toutes les dimensions, en une entrée — et n'écrit que ce qui change, une fenêtre percée à la main survit ; deux murs qui se croisent montrent le dernier posé, et en retirer un rend à l'autre ce qu'il couvrait ; un Ctrl+Z rend les blocs ET le document ; le terrain jamais généré se vérifie AVANT la première écriture ; un échec en route défait ce qui était écrit, et un échec qu'on ne peut défaire se dit ; un type employé ne se supprime pas ; un modèle tracé deux fois ne fait qu'UN type ; les bornes et l'appartenance d'un élément se disent sans le rendre, et l'élément sous une case est le dernier posé ; et le document se relit à l'identique et refuse ce qu'il ne comprend pas ; et MODIFIER un élément : changer son type ne redessine que lui, le remonter n'écrit que ce qui change, déplacé il garde son RANG dans le composite — ce qui a été posé après lui reste dessus —, une dalle change de type et de hauteur ; ce qu'une pose refuserait se refuse sans rien écrire, le terrain jamais généré compris ; un élément inchangé ne laisse aucune entrée ; et les paramètres de l'entrée disent l'élément tel qu'il DEVIENT |
| `tf-ops` ouvertures | 36 | les OUVERTURES hébergées dans un mur typé : une porte perce l'épaisseur ENTIÈRE et se pose dans la rangée du milieu, ses deux moitiés ou rien ; `facing` et `hinge` suivent la règle du jeu, battant par battant, retournée et en miroir ; une vitre se relie selon l'axe du mur ; une épaisseur paire, un passage sans bloc ; la baie se compte depuis le PREMIER point du pan ; changer le type du mur, l'abaisser ou changer le type d'ouverture les redessine — serrées, jamais sur un jambage ; retirer le mur les emporte dans la même entrée, et un Ctrl+Z rend tout ; le curseur CENTRE la baie entre les jambages, et au croisement de deux murs c'est le dernier posé qu'on perce ; et le document passe en version 2 sans rien changer à la version 1, se relit à l'identique, et refuse ENTIER une ouverture qui ne désigne pas un vrai pan ; et une ouverture MODIFIÉE : elle suit son mur déplacé, glisse le long de son pan, se retourne en ne réécrivant qu'elle — serrée par un mur abaissé depuis, sans buter sur lui : seule une baie qui CHANGE se revérifie —, se refuse sans rien écrire si elle ne tiendrait pas, se revérifie quand elle change de PAN — même à case égale —, et ne change jamais de mur ; et les débuts possibles sont EXACTEMENT ceux que la pose accepte, case par case, jusqu'au pan où une seule tient |
| `tf-ops` toits | 29 | les TOITS depuis une emprise : deux pans pairs dos à dos, impairs sous un faîtage, nord et sud le même toit ; deux cases de profondeur dos à dos — c'est le dehors qui dit où descendre — et, à croupe, leurs bouts tournés ; le débord qui descend d'une marche par rangée et fait le tour des angles ; les pignons sous les pans, jamais sur le débord ; une croupe qui monte de tous ses bords, angles tournés, sommet pair en POINTE et impair sous le faîtage, arête impaire tout en faîtage ; une noue en marches intérieures sur sa diagonale ; un appentis qui regarde son bas, ferme son mur haut et monte vers ce qu'il regarde, dans les quatre sens ; que CHAQUE marche porte la forme que le jeu recalculerait, contre une transcription indépendante de `getStairsShape`, sur plus de 50 000 marches ; une pièce par colonne, des couches disjointes ; au plafond comme au fond du monde, ce qui tombe dehors n'est pas posé ; que l'emprise, les bornes et l'appartenance disent ce que dit le rendu, case par case ; le coût borné avant de construire, le trop large refusé avant toute réservation ; et le document en version 3, relu à l'identique, refusé dans une version d'avant; AU HUITIÈME PRÈS : à 45° les cases mêmes du toit d'escaliers, six huitièmes la moitié basse pleine ; à la pente 1 des dalles alternées ; raide, chaque colonne d'un tenant et collée à sa voisine d'aval |
| `tf-ops` baguette | 9 | la BAGUETTE : la diffusion suit une référence lente dans les deux voisinages, une diffusion tronquée garde les cases les plus PROCHES, la question « ce bloc compte-t-il ? » se pose une fois par état ; et de bout en bout sur une copie de travail — le bloc, l'état exact, tout sauf l'air, la portée et la limite qui coupent et le DISENT, et le plancher du monde qui n'est pas une coupure |
| `tf-ops` creuser | 12 | `//hollow` : le critère est TOPOLOGIQUE, et un coffre vidé ne revient pas en fantôme |
| `tf-ops` extrusion | 16 | l'EXTRUSION : la face reste dans son plan, ne passe pas par les coins, s'arrête où le critère le dit et, tronquée par sa limite, le DIT ; le bord des entiers n'est pas une voisine ; le front d'une boîte est sa tranche, celui d'un U le haut de ses deux bras ; la boîte lue suit le sens du geste ; une colonne avance dans l'air jusqu'à l'obstacle et recule jusqu'au vide, ni l'air ni la forme ne s'extrudent, les couches sont bornées ; un mur tiré puis ramené, la boîte et ses cases qui extrudent pareil, une seconde passe qui échoue et défait la première, zéro couche qui ne fait rien |
| `tf-ops` pivot | 19 | TOURNER SUR PLACE (`//rotate`, `//flip`) : la boîte tourne autour de son centre en division TRONQUÉE — quatre quarts de tour et chaque geste suivi de son inverse la ramènent au bloc près, sur toutes les parités et de part et d'autre de zéro — ; chaque case a son arrivée, distincte ; chaque bloc arrive sur sa case pour les cinq transformations, et l'air de l'extrait laisse le terrain de l'arrivée en place ; un lasso tourne pour ce qu'il est, son air compris s'il le faut, son dehors jamais écrit ni compté ; compter compte les DEUX passes ; coffres et règles suivent ; une pose ou des entités qui refusent ne laissent rien, et une arrivée dans du terrain absent se refuse AVANT d'écrire |
| `tf-assets` occupation | 5 | l'OCCUPATION d'un état en huitièmes, sur un pack écrit à la main : le bit suit l'ordre YZX, un huitième est plein à la MOITIÉ pile, deux morceaux s'additionnent ; la dalle en bas, en haut et VERTICALE (le sens des rotations du jeu), l'escalier dans ses quatre directions, retourné et vertical, le modèle vide ; le quart de bloc suit son arête et l'angle NÉGATIF se lit ; chaque état déclaré, dans l'ordre des règles, une règle répétée comptée une fois, et la première variante d'une liste |
| `tf-assets` climat | 12 | la couleur d'un biome, DÉRIVÉE : table × température |
| `tf-assets` pack/textures/rotation/jeu/codex_reel | 73 | parents, uv, atlas, `.jar`, détection d'installation ; et qu'étendre l'atlas par une texture plus GRANDE donne, couche par couche, les pixels d'un bâti direct — plafond compris ; qu'une teinte ne se pose que sur ce que le JEU teint — l'herbe et ses cousines, les feuilles, l'eau ; ni la pierre, ni le quart de bloc de pierre, ni une chaîne ; sur le codex RÉEL, que l'eau et la lave n'ont aucun cube qui double leur surface et que leurs textures se trouvent sans repli — et qu'un `TF_PACK` relatif se lit depuis la racine du dépôt, au lieu de faire sauter le test en disant « non défini » ; et, compté sur le vrai pack, ce que le rendu ne pose pas encore — aucune portion de tuile sur un cube plein, 299 blocs à élément penché |
| `tf-assets` uv | 7 | le SENS d'une texture, éprouvé par ce qu'il doit vouloir dire : les uv par défaut sont la projection de l'élément sur sa face ; sans `uvlock` la texture suit la géométrie, sommet par sommet, sur 400 éléments tirés au hasard dans toutes les rotations ; avec, elle reste alignée sur le monde ; une bûche couchée garde ses fibres le long de son axe ; et le catalogue donne à chaque face la rotation ET l'`uvlock` de SA variante |
| `tf-assets` fluides | 4 | quel état porte un fluide — `level`, `waterlogged=true` sur n'importe quel bloc, `minefield:*` compris, et les cinq blocs pleins d'eau EN DUR — quand le pack n'en dit rien ; que l'eau reste de l'AIR pour les passes de blocs, qu'un escalier inondé est un modèle ET de l'eau, qu'une croix de varech n'arrête pas un fluide ; et que chaque face trouve sa couche, le voile se repliant sur le courant |
| `tf-assets` couleur | 17 | la COULEUR d'un bloc : OKLab rejoint une voie INDÉPENDANTE (sRGB → XYZ, puis les M1 et M2 d'Ottosson, ancrée à sa table) partout à 2·10⁻³ près, et les primaires de CSS Color 4 à 2·10⁻⁵ ; le blanc et les gris sur l'axe neutre, l'aller-retour, l'écart est une distance, un octet sRGB fait l'aller-retour et la conversion SATURE (NaN et −∞ à 0, +∞ à 255) ; un damier vu de loin est un gris LINÉAIRE (l'octet 188, pas 127,5) et chaque pixel pèse son alpha ; chaque face pèse son AIRE (la bûche, la dalle), une frange teintée ne pèse que ce qu'elle COUVRE et la teinte ne touche que les faces qui la demandent ; ce qu'on voit au travers n'est pas opaque, une croix n'est pas un cube ; une face sans aire ne compte pas, ni une face qu'aucun f32 ne sait peser (aire indéfinie ou infinie), et un bloc sans face visible n'a pas de couleur ; la table se range par nom et garde la première couleur |
| `tf-assets` vignette | 11 | l'ICÔNE d'un bloc, sur un pack écrit à la main : chaque face vue à sa place et à son ombrage, chaque texture dans le SENS du jeu (un damier de quatre couleurs), une dalle qui remplit son icône avec sa marge des deux côtés, le cuboïde le plus proche devant — toute une colonne, et le fond ne transparaît pas à l'arête de deux faces —, la teinte là où la face la demande, une croix de plante à plat et teinte, des bords adoucis, un élément démesuré qui n'efface pas le reste, rien à dessiner pas d'icône, et les mêmes octets à chaque calcul |
| `tf-mesh` biomes | 7 | le biome traverse jusqu'au quad, et ne coupe QUE les teintés |
| `tf-mesh` mailler/chantier | 55 | glouton contre naïf, case par case ; que mailler dans un EXTRAIT de la grille rend ce que rend la grille entière, biomes compris ; que des maillages TENUS par section valent la liste retriée, ordre et totaux compris ; qu'une case que la grille ne porte pas vaut de l'AIR même quand l'état n° 0 de la table est un bloc plein ; que remailler ce que le CONTENU d'une boîte touche — avant et après — rend le maillage complet, sur des cellules entières tirées au hasard ; et le remaillage PARTIEL : la marge d'une case, l'ordre qui reste trié, et une section vidée qui perd son maillage ; que la marge en CROIX suffit — remailler la croix après des éditions tirées aux arêtes et aux coins rend exactement le maillage complet ; et que le remaillage partiel en parallèle rend les mêmes lots dans le même ordre ; et avec de l'EAU, que remailler la croix ET les voisines qui portent une case de fluide À UN BLOC de l'édition rend le maillage complet — la croix seule, témoin, se trompe 14 fois sur 150 —, que ces voisines se jugent à la CASE et pas à la palette, et qu'une section NOYÉE rend le lot vide des trois passes sans les faire (compté : aucune lecture d'opacité), y compris quand une voisine éditée loin de leur frontière change sa palette ; et qu'une hauteur hors de ce qu'une adresse de section désigne ne s'ENROULE pas — y = 4 100 se lisait dans la section de y = 4, les deux bouts (−2 048 et 2 047) se lisent, rien au-delà dans un sens comme dans l'autre ; que le voisinage rempli par bandes est celui qu'on lisait case par case, les 5 832 cases, sur des sections de toutes les sortes ; que la carte d'opacité est la lecture de chaque case, drapeaux compris ; que sauter la passe de modèles ne perd aucune pose ; et que la gloutonne par bits rend les quads de sa version d'avant, dans le même ordre |
| `tf-mesh` fluides | 14 | la passe de FLUIDES contre une référence INDÉPENDANTE qui transcrit le code du jeu case par case, croisées sur soixante mondes (252 616 faces) ; et à la main : 227/255 au milieu d'un lac, 174 pour une source seule, un côté de colonne pleine fusionné, l'angle du courant, le voile contre le verre, un bloc inondé qui fusionne avec l'eau, la lave sans biome, la frontière de biome qui coupe l'eau et pas la lave, un dessus caché sous la pierre seulement à 255 |
| `tf-render` orientation | 2 | **au pixel**, par les deux passes : une tuile à QUATRE quadrants, et chaque point de chaque face comparé à la règle du jeu — dix variantes, avec et sans `uvlock` ; 1 920 points. C'est ce test qui a trouvé le quart de face jamais dessiné |
| `tf-render` rendu | 31 | **au pixel** : ombrage, teinte, dalle, alignement WGSL ; qu'une arène à TROUS dessine au pixel près l'image d'une arène neuve, vue des deux côtés ; qu'une scène SYNCHRONISÉE dessine ce que dessine une scène neuve à travers croissance, départs, marge et rechargement, qu'elle ne montre jamais ce qu'elle n'a pas reçu, et qu'elle n'envoie que ce qui a changé (compté à l'octet) ; que la teinte de biome atteint AUSSI les blocs-modèles ; que le quadrillage est dans la MÊME unité que la géométrie ; qu'une DEMI-teinte ne se délave pas — les primaires saturées sont des points fixes de la conversion sRGB et ne prouvaient rien ; et qu'une arête qui passe DERRIÈRE la caméra reste une ligne, ni aplat ni rien, même derrière une arête que la découpe retire — et qu'un calque tout entier hors du champ ne coûte pas d'appel |
| `tf-render` zone | 4 | **au pixel**, PLUSIEURS VUES : une vue rendue dans une ZONE est l'image de la vue rendue seule dans une cible de sa taille ; deux vues côte à côte gardent chacune SA caméra — une soumission par vue, sans quoi la seconde écrase la caméra de la première ; une zone qui déborde se rogne à la cible ; une face carrée reste carrée dans une zone qui ne l'est pas |
| `tf-render` fluides | 10 | **au pixel** : vingt octets par face, des champs empaquetés qui ne se marchent pas dessus ; qu'un côté monte du côté de sa PREMIÈRE hauteur, sur ±Z comme sur ±X où ses rangées sont le premier axe du plan ; qu'un dessus monte chacun de ses quatre coins ; que l'eau laisse voir ce qu'elle recouvre et la lave non ; que l'eau n'écrit pas la profondeur ; et qu'une scène SUIVIE montre les fluides d'une scène neuve, à l'arrivée, au départ d'une section, et pour une scène neuve qui rattrape une arène déjà synchronisée ; et que la coupe d'une vue — horizontale comme VERTICALE — retire l'eau comme la lave, sans aplat : une eau tranchée n'est pas un mur ; et qu'à un tiers de bloc SOUS la coupe la nappe reste entière, l'image au pixel près — la règle est stricte pour les fluides comme pour le reste |
| `tf-render` champ | 7 | la découpe des lignes au champ de la caméra : sur 2 000 segments tirés d'une graine, tout ce qui reste est DANS le champ et tout ce qui était visible est RESTÉ ; un segment qui traverse l'œil commence au plan proche, un segment qui file au loin s'arrête au plan lointain, un segment qui sort par le côté s'arrête au bord |
| `tf-render` controles | 19 | le pilotage : le JOUEUR est le point fixe, et les bornes qui évitent une vue dégénérée ; et qu'un pas à droite et le panoramique vont à la droite de l'IMAGE — croisés à la base de la caméra sous quatre caps et quatre pentes : le pas de côté allait à gauche depuis le début ; et qu'un cadrage DEPUIS UN CÔTÉ regarde de ce côté, la boîte entière dans l'image, et qu'une direction nulle ou infinie retombe sur les trois quarts ; et l'ORBITE : elle recentre sans tourner, tourner autour tourne le regard comme le vol, la pente reste bornée, approcher garde le pivot et s'arrête aux bornes, glisser emmène le pivot sous la main — croisé à la projection —, et une fenêtre sans hauteur n'envoie pas le pivot à l'infini |
| `tf-render` plan | 13 | **au pixel**, la vue en PLAN : en orthogonale ce qui est haut n'est pas plus gros (le témoin en perspective, si) ; la coupe retire le dessus et remplit d'un aplat EXACTEMENT les pixels de ce qu'elle tranche — en perspective aussi ; un bloc-modèle tranché se remplit, un bloc PLAT jamais ; un clic en plan vise ce que l'image montre ; et sans GPU, qu'un point du rayon d'un pixel retombe sur ce pixel par la matrice — perspective, plan, plan tourné, trois formats —, plans proche et lointain en 0 et 1, y compris un plan proche AU-DESSUS de l'œil ; la coupe VERTICALE d'une élévation : ce qui est devant part, ce qui est derrière ne change pas d'un pixel, ce qu'elle tranche se hachure dans SON plan — cubes comme blocs-modèles ; un poché qui ne dépend ni de l'épaisseur tranchée ni de la PROFONDEUR (la scène et la coupe décalées d'un bloc : pas un pixel de différence) ; et pile sur la coupe, l'image et `Coupe::ote` gardent la même face |
| `tf-render` coupe | 4 | la COUPE, une seule règle : `laisse_voir` dit ce que dit la force brute pour toute coupe — d'axe, penchée, et PRESQUE d'axe (une composante à 1 tout rond en `f32`) — et s'accorde au `ote` des shaders ; pile sur une face, elle tranche toujours du même côté ; `resserrer` garde EXACTEMENT ce que la coupe laisse voir, case par case dans les six sens, et laisse une coupe penchée telle quelle ; une coupe verticale passe par l'œil, sa normale horizontale même pour un regard penché |
| `tf-render` viser | 26 | quel bloc et quelle FACE sous le curseur ; que poser et casser ne visent pas la même case ; que les DEUX tables de directions disent la même chose ; le GESTE SketchUp complet, de bout en bout ; et que le rayon lancé vers un pixel passe par ce que la PROJECTION du shader y dessine — trois formats d'écran, loin du centre — et que le pixel où un bloc est dessiné, compté depuis le haut comme une souris, désigne ce bloc-là et pas celui du milieu ; et le PLAN de référence, touché comme le dessus d'un sol — d'en dessous comme un plafond —, seulement devant l'œil et à portée ; et qu'une FRONTIÈRE quelconque — le pan d'un mur sur lequel on trace — se touche comme le demi-monde plein qu'elle borne, sur chaque axe et dans les deux sens (même case, même case d'avant, même face, même distance que la marche de `viser`), et refuse ce qu'un plan de sol refuse ; un rayon RASANT, presque parallèle, coupe le pan là où le demi-monde plein l'arrête — aucune garde « presque parallèle » ne le fait taire — et l'œil posé sur le pan ne voit rien devant lui |
| `tf-world` decoupe | 17 | les cellules de chunk et de `.mca` ; que `//chunk` ÉTEND sans rétrécir ; et qu'il ne suffit PAS à l'étage palette sans la hauteur |
| `tf-world` selection | 24 | deux coins, `//expand` qui ne se retourne pas, la face qu'on attrape, le VERROU que la pose impose, et le POUSSER-TIRER : combien de blocs un rayon désigne le long d'un axe, et la TRANCHE que le geste écrit ; et l'ARTICLE de chaque côté — « l'ouest », « l'est », « le haut » —, tiré de la voyelle et non d'une seconde table |
| `tf-world` inference | 15 | accrocher à ce qui est bâti : un axe = un plan, deux = une droite, trois = un point |
| `tf-app` etat | 86 | la JONCTION que la coque fait : viser → accrocher → poser, et que l'axe de POSE ne s'accroche pas ; que le verdict de sélection se COMPTE ; que la PIPETTE prend le bloc visé sous son état exact, que « Poser » l'envoie sous la clé du décodeur, et qu'un clic dans le ciel ne vide pas la main ; et l'outil COMPOSANT : il pose la définition choisie au point de pose dans l'orientation choisie, le clic droit la tourne d'un quart de tour, l'instance visée vient du document PUBLIÉ, et une définition disparue — ou un autre monde — fait oublier ce qu'on avait choisi ; et les ÉCHANGES : chaque format se range là où l'outil qui le lit le CHERCHE — Litematica et WorldEdit dans l'installation, le bloc de structure dans le MONDE ; un nom devient un nom de fichier sans perdre un accent ni un hangeul, et un nom réservé de Windows (`CON`, `lpt1.txt`, `COM¹`) prend un préfixe ; les fichiers trouvés se listent du plus récent — le `.schematic` d'avant 1.13 compris, que la lecture NOMMERA, et le dossier d'export tapé aussi, une seule fois ; exporter demande une sélection ET un dossier ; « Coller » pose le presse-papiers au point de pose et son CONTOUR d'arrivée dit où, tourné avec lui — un composant aussi ; un presse-papiers neuf met l'outil en main ; et un fichier d'un Minecraft plus récent que le monde se signale ; et la visée SOUS LE CURSEUR : un curseur loin du centre désigne ce qui est sous lui et le coin s'y pose, la visée se FIGE hors de la scène sans lancer de rayon, une face attrapée sous le curseur ne saute pas au premier mouvement, le bouton ARME la pipette — qui sert une fois, reste armée dans le vide, et qu'Échap range avant de quitter —, et le bloc visé a son contour, un cheveu hors du bloc ; et le PLAN DE RÉFÉRENCE : dans un monde vide, un rayon qui ne touche rien vise le plan comme un sol ; un bloc gagne toujours, devant le plan comme derrière ; le plan ne se nomme ni ne se casse ; le monde ouvert l'allume à la hauteur de son apparition, bornée ; un monde sans contenu se cadre sur lui ; et sa grille suit le regard, alignée sur les chunks ; et le TIRAGE à distance tapée : une face attrapée et relâchée sans bouger reste EN MAIN ; un chiffre tapé pendant le tirage puis Entrée — ou le second clic — la pousse d'exactement autant, dans le sens du geste ; un tirage qui a bougé part au relâchement, sauf s'il attend une distance ; Échap lâche le tirage avant d'effacer la saisie, et changer d'outil ou de mode le lâche aussi, la sélection rendue ; TOURNER, RETOURNER, DUPLIQUER : Ctrl+R tourne la sélection sur place et elle SUIT, forme libre case par case ; Ctrl+M retourne le long du REGARD — le haut de l'image en plan — ; Ctrl+J duplique d'un pas de la sélection vers le regard ; sans sélection ou un geste en main, ils le DISENT ; avec Coller ou Composant en main, Ctrl+R et Ctrl+M tournent la POSE et pas le monde ; que le second point du MÈTRE suit la visée de chaque image jusqu'au clic qui le fige, et que son repère à l'écran se relève avec la caméra — derrière l'œil, aucun ; et qu'un tirage tenu garde SA vue : la souris passée sur une autre ne la rend pas active |
| `tf-app` chantier | 9 | **tournent désormais partout**, sur le codex écrit à la volée quand `TF_PACK` manque ; la jonction coque ↔ fil : ce que le fil écrit, la coque le RELIT — depuis la copie de travail, jamais depuis la source ; que la SAUVEGARDE porte le monde d'AVANT octet pour octet ; et que le remaillage INCRÉMENTAL donne exactement la même scène qu'un rechargement complet, y compris quand une section se vide ou qu'un état inconnu apparaît (demande `TF_PACK`) ; et qu'un `//move` de deux cents blocs en diagonale ne remaille — et ne DÉCOMPRESSE — que ses deux bouts, 11 sections au lieu de 196, annulation comprise, pour la même scène qu'un rechargement complet |
| `tf-app` moteur | 54 + 1 unitaire | le fil : que l'interface ne bloque JAMAIS, qu'une commande rend exactement une réponse, et qu'une commande fautive revient en échec sans tuer le moteur — une commande qui PANIQUE aussi : l'échec nomme l'opération et la panique, le fil reste vivant, la commande suivante passe et l'historique ne garde que ce qui a réussi ; que chaque action est rangée dans la séance, dans l'ordre, et la séance fermée APRÈS la dernière ; qu'une annulation refusée ne bouge pas le curseur ; qu'un journal qui ne s'écrit pas se DIT ; et que les ZONES à remailler ne gardent que les chunks de blocs de la dimension regardée, un chunk une fois, borné par ce que l'opération a écrit ; et que les COMPOSANTS passent par le fil — créer, poser, mettre à jour, annuler, refaire, détacher, renommer — avec leur document PUBLIÉ qui suit chaque pas, annulation comprise, publié dès le lancement, jamais réécrit s'il est illisible, et dont la version ne bouge pas quand il ne change pas ; et les ÉCHANGES par le fil : un export ne remplace JAMAIS le fichier d'hier (« porte (2).litematic »), l'import publie un presse-papiers qui dit sa source et sa version, ce qui se colle est ce qui s'est copié, un Ctrl+Z le défait, et seul le collage entre dans la séance — exporter et importer n'écrivent rien dans le monde ; copier la sélection puis coller TOURNÉ donne la copie tournée ; coller sans l'air garde ce qui est là, avec l'air creuse ; un presse-papiers vide, un fichier illisible ou absent se disent par leur nom, sans rien charger ; et qu'un « Remplir » qui déborde de la carte DIT combien de chunks il a sautés faute de terrain ; et qu'une sélection tout entière hors de la carte dit POURQUOI rien n'a changé ; et qu'une FORME LIBRE traverse le fil — poser un L n'écrit que ses trois cases, et la baguette partie de l'une rend exactement celles-là, ni le terrain autour ni une de moins ; et que l'HISTORIQUE est publié AVANT la réponse, se remonte de plusieurs pas par le même `defaire` que Ctrl+Z, et garde les actions défaites au lieu de les oublier ; et que les MURS TYPÉS passent par le fil — tracer, modifier le type (ses deux murs suivent), annuler, refaire, renommer, retirer, supprimer le type — le monde portant à chaque pas exactement ce que le document PUBLIÉ dit, case par case, ce document publié dès le lancement et jamais réécrit s'il est illisible ; et qu'un trait de SCULPTURE se journalise sous le nom de son GESTE, n'écrit que ses cases — creuser vide la diagonale, ajouter n'y remplit que l'air — et se défait d'un Ctrl+Z ; que tourner, retourner et dupliquer passent par le fil sous le nom de leur GESTE, une entrée de journal chacun, chaque case à sa place et un Ctrl+Z qui rend les deux boîtes ; et qu'une FORME posée au clic, de l'état au monde, se journalise « Poser une sphère » puis « Creuser une sphère », n'écrit que ses cases et rien d'autre de sa boîte, et que deux Ctrl+Z rendent le monde — et qu'une forme qui ne tient pas dans sa boîte revient en échec sous le nom de son geste, sans rien journaliser, puisque c'est le FIL qui juge les cases ; et que RANGER un plan passe par le fil : vide, il ne range rien et le dit ; plein, le `.schem` naît dans son sous-dossier, se relit en Sponge v3, n'en écrase jamais un autre et se recolle en ce qui s'est copié — sans rien au journal ni à la séance ; et qu'un TEXTE écrit au clic se journalise « Écrire « … » » puis « Graver », n'écrit que ses lettres sur ses couches d'épaisseur, se défait de deux Ctrl+Z, et revient en échec sous son geste hors de la hauteur du monde ; et qu'un CHEMIN posé à Entrée se journalise « Poser un chemin (droite, 3 nœuds) » puis « Creuser… », pose les cases du segment discret et rien d'autre, se défait de deux Ctrl+Z, et revient en échec sous son geste hors du monde ; et qu'un geste en SYMÉTRIE est une seule entrée de journal, « Poser un cube · symétrie ×4 », chaque image sur la case que `Symetrie::case` désigne et rien d'autre de la zone, défaite d'un Ctrl+Z et refaite d'un Ctrl+Y ; et un bloc posé — le chemin des commandes `Appliquer`, qui n'est pas celui des gestes tracés — l'est sur ses quatre images ; et que la FICHE d'un élément et le moteur ne se contredisent pas : quatorze candidats joués par la fiche PUIS par le fil — chaque refus de la fiche est un refus du moteur, avec sa phrase, et chaque « modifié » se fait —, le terrain jamais généré, que la fiche ne peut pas voir, étant le seul écart, et ÉCRIT ; et qu'un trait de RELIEF se journalise sous son geste — « Relief · élever », « Relief · aplanir » —, monte ou descend la surface AVEC sa peau, et se défait d'un Ctrl+Z ; aplanir une bosse à la hauteur pressée rend le sol d'avant ; et que le POT remplit une salle par le fil — exactement elle, « région de 210 case(s) », « l'eau jusqu'en y = 14 » en bassin, défaite d'un Ctrl+Z —, qu'une FUITE revient marquée, sa case et son côté dans la phrase, sans rien écrire ni journaliser, et qu'une fuite d'une opération APPLIQUÉE garde la phrase du moteur; et la NOMENCLATURE dans le fil : relevée sous son numéro, une charge illisible revient en échec SOUS SON NUMÉRO — anonyme, la demande resterait pendante —, et la ligne d'état dit ce qu'elle compte : objets, lignes, cases, ce qui n'a pas d'objet et les chunks jamais générés, chacun seulement s'il y en a |
| `tf-app` seance | 1 | la jonction de bout en bout sur un vrai monde : éditer, fermer, rouvrir, annuler l'action d'hier, fermer — et plus rien ne traîne |
| `tf-app` vide | 3 | un monde VIDE de l'ouverture à l'écran : une save sans une région s'ouvre, un « Remplir » y crée ses chunks par le fil moteur, le remaillage les MONTRE et l'annulation les retire de l'écran ; la même chose dans une cellule arrivée VIDE en volant ; au-delà du plafond de création, la réponse le dit en termes de monde vide ; et le découpage se pose sur le plan |
| `tf-app` accueil | 8 | l'ACCUEIL sans fenêtre : les saves des installations se proposent et le travail pas encore écrit se SIGNALE ; ce qui n'est pas une save est refusé en le disant ; un `level.dat` glissé désigne son dossier ; un chemin collé avec ses guillemets se comprend ; les récents montent en tête, sans doublon, bornés, et un récent qui n'est plus une save ne se propose pas ; un monde s'ouvre là où l'on joue ; et les assets viennent de l'installation du monde — jamais d'un launcher sans version téléchargée ; et « Parcourir… » part des saves de la première installation qui en a, puis rend son chemin par le chemin d'un chemin TAPÉ — refusé comme lui, `level.dat` compris —, un import part comme un import tapé, un dossier d'export remplace le champ |
| `tf-app` changer | 2 | changer de monde dans la même fenêtre donne EXACTEMENT la scène d'une ouverture directe, sans rien de l'ancien monde inscrit à la fenêtre de résidence ; la copie jetable de l'ancien part avec lui, celle d'une séance non |
| `tf-app` interface | 57 | que CHAQUE genre de paramètre a son champ — le formulaire se génère, il ne s'écrit pas ; qu'une valeur du mauvais genre est refusée au lieu d'être convertie ; en pilotant egui sans fenêtre (focus, puis Entrée), que le champ de bloc COMPLÈTE ce qui n'est pas encore un bloc sans remplacer un identifiant exact par un voisin ; et que la fiche des composants se dessine, document lisible ou non, sans rien envoyer d'elle-même ; et que la section ÉCHANGES et la fiche « Coller » se dessinent, presse-papiers vide ou plein, fichier plus récent que le monde compris, sans rien envoyer d'elles-mêmes ; et, en lisant le TEXTE de l'image faite, que sur le plan de référence « Sous le curseur » dit la hauteur du plan, même vu d'en dessous, et ne propose pas de casser ; que les titres des fenêtres suivent l'ALLURE du thème — « Sélection » chez Apple, « SÉLECTION » sur le site, d'une même source en casse de phrase ; qu'un clic sur la rangée du titre DÉPLIE puis REPLIE sa section, sans rien envoyer au moteur ; et que la case active de la barre de blocs se lit à 4,5:1 sur chaque thème — mesuré sur la couleur que l'image DESSINE, pas sur une paire choisie d'avance ; et que la fiche du TYPE DE MUR dit où en est le type — pas encore posé, « Colombage · 2 murs », « Mettre à jour · 2 murs » quand un champ change, le mur sous le curseur, un document illisible — sans rien envoyer d'elle-même ; et que la BIBLIOTHÈQUE se dessine — vide, pleine, une recherche qui ne trouve rien, une liste tronquée, le rangement ouvert avec le chemin où le plan ira — sans rien envoyer ni ouvrir ; et que Ctrl+P met la fenêtre de la BIBLIOTHÈQUE devant, rouverte si on l'avait fermée — son témoin, le même écran sans Ctrl+P, la laisse derrière son onglet ; et que la fiche du TEXTE dit ce qu'elle va poser — sa taille et ses blocs, épaisseur comprise, ou le caractère que la police n'a pas — et qu'on tape « fy » dans son champ sans changer d'outil ; et que la fiche du CHEMIN dit ce qu'elle va poser — ses nœuds et sa longueur, jusqu'au curseur compris — ou ce qui l'en empêche, et ne montre le mou et l'arche que pour la chaînette, la coupe que pour un rayon ; et que la GRILLE des outils compte ses colonnes sur sa largeur — puis, en lisant les icônes de l'image faite, qu'elle montre chaque outil UNE fois, sans chevauchement, du portable de 1 366 × 768 au grand écran, dans les deux thèmes et les deux modes ; qu'un clic dans la grille prend l'outil ; et que la COLONNE de la vue se pose sur la vue active et bascule ce qu'elle nomme ; et que la fiche de la SYMÉTRIE dit ce qu'elle répète — comment poser le nœud, puis le nœud en blocs, la rotation et « ×8 », de quoi le retirer — et que la barre d'état la rappelle d'un outil à l'autre, « pas cet outil » quand il ne se répète pas ; et, en lisant la SOURCE de la coque, qu'aucune phrase n'a de trou au milieu ; et les ONGLETS de vues enregistrées : au coin haut-gauche de la vue, sur une rangée et dans l'ordre, l'épinglée avec son épingle ; un clic MÈNE à la vue, image comprise ; le clic droit propose épingler, renommer, déplacer, retirer — et retire ; renommer au clavier : le champ prend le clavier tout seul, Entrée valide, Échap annule ; et les GROUPES d'outils redonnent la grille, chaque outil une fois et dans l'ordre, un groupe dans un seul mode ; en élévation, la tête de chaque niveau se pose SUR sa ligne, au bout droit du CADRE de la vue — un clic y bâtit, la glisser déplace le niveau de ce que la souris a parcouru, mesuré depuis la PRESSION ; et les NOTES : chaque étiquette CENTRÉE sur sa pointe plus son décalage, la pointe là où la caméra la met, son texte dedans ; glisser la déplace de ce que la souris a parcouru, sans la choisir ; un clic la choisit, outil Note en main ; le clic droit propose de modifier ou de retirer — et retire, le choix restant sur la même note ; la fiche dit ce qu'un clic posera, refuse une tabulation AVANT le clic, et montre la note choisie et son lieu sans rien poser ni écrire ; une note CACHÉE pâlit et sa flèche passe en tirets, sans liseré — mesuré contre un témoin, la même image sans rien devant ; et le NAVIGATEUR DE PROJET : *Affichage › Navigateur de projet* met sa fenêtre devant ; demandé au LANCEMENT (`--projet`), animations du thème actives, ses lignes sont à l'écran et la demande retombe ; ses rubriques disent leur compte, un clic sur un niveau ouvre son plan sans rien envoyer au moteur, la recherche filtre et dit quand rien ne répond ; et la FICHE de l'élément choisi, dans les deux modes : ce qu'il est, sa taille et ses ouvertures, son type « le sien » ou « au lieu de », ses champs, « modifié » puis le refus du moteur, le pan et les deux sens d'une porte — pas d'une fenêtre —, sans rien envoyer d'elle-même ; et que choisir un élément met sa fenêtre DEVANT, même derrière l'onglet du navigateur ; et que la fiche du RELIEF se dessine depuis les descripteurs des DEUX opérations, l'atténuation une seule fois, et dit ce que fait chaque bouton ; et que celle de la PENTE dit ce qu'elle va faire — comment poser le départ, puis la hauteur et la longueur de la rampe (ou le rayon du cône), l'arrivée tenue —, ou le refus du moteur MOT POUR MOT, sans rien envoyer d'elle-même ; et que celle du POT dit ses quatre étendues et la phrase de la sienne, la portée en blocs sous le curseur — serrée au plafond, coupée au fond du monde — ou où elle se montrera, et la fuite marquée avec son côté; et que la NOMENCLATURE se dessine : « relevé en cours… » pendant le relevé, la liste en piles et en boîtes, ce qu'aucun objet ne pose nommé à part — du feu seul n'est pas « que de l'air » —, des boutons éteints qui ne disent rien ; et qu'une section à AMENER dans sa fenêtre l'est vraiment : un pli qui s'ouvre sans défilement attend la fin de son dépliement ; et qu'une fenêtre FERMÉE qu'on demande se rouvre ; et qu'un bloc tapé AVEC son état — `oak_stairs[facing=east]` — est reconnu, pas « inconnu », la phrase ne remplaçant que l'absence de proposition |
| `tf-app` disposition | 12 | la DISPOSITION des fenêtres, pure : seize fenêtres, chacune dans la liste une fois avec son nom, chacune dans ses MODES ; la disposition d'Axiom par défaut — les outils à gauche, la vue au milieu, les fenêtres de blocs à droite ; montrer rouvre une fenêtre fermée À SA PLACE, près de ses voisines par défaut, la met devant, et ne la dédouble jamais ; une fenêtre hors de son mode est refusée ; la vue principale ne se ferme pas ; réinitialiser rend le premier lancement ; les vues s'accordent à la liste de l'état dans les deux modes ; le fichier rend la même disposition, et REFUSE au moindre doute — format, version, un nom de vue vide, trop long ou en double ; ce qui se relit est ASSAINI — un onglet en double, une vue flottante, une fenêtre hors de son mode, des traductions anglaises |
| `tf-app` palettes | 9 | les FAVORIS et les PALETTES nommées, purs : l'étoile se pose et se retire une fois, les favoris ont un plafond et se déplacent ; un nom de palette se vérifie — vide, trop long, pris à la casse près —, les palettes se créent, se renomment, se remplissent sans doublon, dans leurs plafonds ; le fichier rend les mêmes palettes, et se refuse ENTIER au moindre doute ; une PROPRIÉTÉ d'état se pose et se retire sur la clé triée, sans propriété il reste le nom seul |
| `tf-app` vues_ouvertes | 19 | PLUSIEURS VUES : une vue de plus part de ce que l'active montre ; activer une vue échange les regards sans rien perdre, et un reste de quart de tour ne passe pas de l'une à l'autre ; le plan de travail est PARTAGÉ ; fermer rend la main à la principale ; une vue se détache — une demande de fenêtre du système, une seule — et se rattache ; un nom se vérifie ; un geste tenu — lasso, trait — garde sa vue ; la vue sous un point se lit dans les cadres, bord droit exclu ; une disposition reprise rouvre ses vues ; un nouveau monde recadre TOUTES les vues ; deux vues côte à côte dans la disposition ; un cadre se met en pixels entiers ; la vue sous la souris est celle dont on VOIT la scène — une fenêtre n'en est pas, et la colonne de bascules posée sur la vue est un voile ; et les fenêtres de blocs : ce qu'elles disent, et que chaque geste de la palette passe par l'état — une étoile refusée n'écrit rien ; et qu'un bloc du serveur s'y montre par son NOM FRANÇAIS — titre et catégorie au Bloc actif, « Sous le curseur » sans l'identifiant, ses initiales sur une tuile sans icône et plus une fois l'icône là, le rayon qui le range, « ce rayon est vide » |
| `tf-app` habit | 11 | que chaque texte de chaque thème — Ardoise (Axiom), Nuit (le site), Graphite (Apple) — et de chaque MODE, accent compris, tient 4,5:1 sur le fond qu'on VOIT : un panneau translucide devant une scène blanche ou noire, une carte, un élément choisi ; que le bouton principal se lit sur son accent plein ; que les couleurs de sens ne se confondent pas ; que les icônes passent devant le texte dans chaque famille ; que le style suit le thème sans toucher aux animations que l'hôte a réglées ; et qu'un contexte sans nos polices ne panique pas — elles s'y posent, et prennent la main à l'image suivante ; que GRAPHITE est le défaut et le premier du menu, jusque sur un contexte nu ; qu'un thème se nomme (« apple », « site » compris) et qu'un mot inconnu se refuse au lieu d'être deviné ; et que l'ALLURE tient ses règles — un contrôle jamais plus rond que ce qui le contient, un texte qui TIENT dans son contrôle, mesuré avec nos polices, et un style qui recopie l'allure |
| `tf-app` glyphes | 1 | que chaque caractère non ASCII que la coque ÉCRIT — lu dans les sources, entre guillemets, hors terminal — existe dans la police d'egui : sans, il s'affiche en carré, sans erreur ni avertissement |
| `tf-app` regles | 8 | qu'une rotation lancée DEPUIS LA COQUE tourne aussi les états — un pack écrit à la volée, des règles dérivées de lui, le fil moteur, la copie de travail relue ; que sans règles la case bouge, l'orientation non, et que la réponse le DIT ; qu'un bloc que le pack ne sait pas tourner se signale autrement ; qu'un `//set` n'attend pas une dérivation en cours quand une rotation, si ; et qu'une dérivation MORTE vaut « aucune règle » au lieu d'un moteur qui attend pour toujours — chaque scénario dans un fil témoin à attente bornée ; et que « Changer d'essence » ATTEND le pack comme une rotation, garde l'état et nomme le renommage dans sa réponse — sans pack, il refuse en disant quoi faire, quand « Remplacer en gardant l'état » passe |
| `tf-app` lissage_formes | 9 | la fiche de « Lisser en formes » lit la FAMILLE dans les règles du pack — la dalle et les escaliers trouvés, les formes verticales et les quarts dits absents, un interrupteur éteint qui retire son genre — et refuse avant le clic ce que le moteur refuserait, avec sa phrase ; sans pack, elle le dit, pendant la dérivation elle laisse partir ; et le fil moteur passe le pack à l'opération : une falaise se lisse en dalles et en escaliers de la famille ; le PINCEAU DE SCULPTURE lisse en formes par le même fil, sa fiche lit la même famille ; la PENTE en formes passe par le fil moteur avec le pack et pose des escaliers, éteinte du bloc plein seul ; le CHEMIN en formes envoie « Poser en formes » dans la famille du bloc EN MAIN et pose une route en dalles, creuser reste creuser; la SPHÈRE en formes s'habille dessous comme dessus par le fil ; le chemin ROND part au huitième, la route à plat par son dessus ; le TOIT en formes attend le pack, se fige sur lui — une matière inconnue refusée avec la phrase du moteur —, propose la matière des escaliers (les planches) ou le bloc en main, se fige au tracé, et se pose sans un bloc hors de la famille et des pignons |
| `tf-app` minefield | 8 | les BLOCS DU SERVEUR embarqués : le fichier se relit, et il est EXACTEMENT ce que l'encodeur écrit — une retouche à la main se voit ici ; chaque état embarqué se TAPE, relu par `cle_de_bloc` ; une liste se relit au bit près (accents, valeur négative, fins de ligne Windows) et se refuse au moindre doute, dix-neuf écarts un par un contre un témoin ; la liste se fait depuis le codex — blocs du serveur seuls, triés, la première fiche gagne, rognée — et refuse ce qui ne s'écrirait pas ; compléter garde ce que le pack déclare ; sur un vrai codex qui n'a que 221 des blocs du serveur, tous sont dans la liste, les absents AVEC leurs propriétés ; et, avec `TF_PACK`, le fichier est celui que le codex du site engendre |
| `tf-app` nuancier | 17 | le SÉLECTEUR DE BLOCS : le visé, puis les récents, puis le monde — pas le pack entier — quand rien n'est tapé ; la correspondance classe avant l'origine, et chaque mot d'une recherche compte ; les états que le JEU a écrits passent avant le nom nu ; la syntaxe du jeu tapée à la main trouve ses états ; un ordre TOTAL, le même quel que soit l'ordre d'entrée ; des récents canoniques, sans air ni doublon, bornés, qui survivent au fichier ; et un bloc inconnu du pack ET du monde qui se signale ; et qu'un bloc à état tapé NU dans un masque d'état exact se SIGNALE — l'herbe que le jeu écrit `snowy=false`, un escalier porté nu ET avec état (« les laissera ») —, que le compte s'arrête aux deux bords de la liste triée, que l'état complet, le nom porté seulement nu, le nom absent, le champ d'arrivée et une autre opération se taisent, et que suivre le conseil garde la saisie ; et le NOM FRANÇAIS des blocs du serveur : il se cherche sans casse ni accent — « encrier », « chene », « chaise chêne », le milieu d'un mot —, sans ses fiches les mêmes mots ne trouvent rien ; un mot entier passe avant un début de mot, qui passe avant un bout, l'identifiant tapé en entier avant tout nom, et un mot qui répond des deux côtés prend le MEILLEUR rang ; la fiche se lit par le nom, l'état n'y change rien, et survit à un changement de monde ; le titre et la bulle ; les RAYONS du catalogue, comptés et rangés de la catégorie la plus fournie à la moins fournie, jamais vides ; et le catalogue qui range et cherche dans un rayon, au plus `max` |
| `tf-app` gestes | 85 | les GESTES purs, sans état ni écran : combiner deux sélections fait ce que dit le mode case par case, et retirer l'emporte sur ajouter ; une sélection vidée n'en est plus une ; une boîte ne se matérialise en cases que sous le plafond ; l'aperçu d'un trait ne se refait que quand il grandit ; un segment se couche sur l'axe en deçà de 22,5° et une longueur tapée compte les deux bouts ; un clic sur le dernier point ferme la dalle sur le premier ; les niveaux s'ajoutent un étage au-dessus du plus haut, le dernier reste et l'actif suit les retraits ; la barre porte neuf blocs lisibles sous un nom court qui garde ce qui les distingue ; une saisie de longueur se tape chiffre par chiffre sans dépasser le plafond ; et UNE table de raccourcis : aucune touche ne sert deux fois, chaque action a la sienne, un modificateur absent compte, et seuls annuler, refaire et retirer un point se rejouent touche tenue ; un rectangle se parcourt en TOURNANT, jamais en croix, et aplati il devient segment puis point ; un coin tapé compte les deux bouts et part du côté de la souris ; une saisie porte une ou deux dimensions (« 5,3 »), et le plafond vaut pour chacune ; et aucune lettre de VOL (ZQSD, WASD) n'est un raccourci sans Ctrl — une touche prise par un raccourci ne vole plus ; que le MÈTRE compte en blocs BORNES COMPRISES (un mur de 0 à 9 fait dix blocs), nomme son axe, donne boîte et diagonale hors d'un axe, ne dépend pas du sens, ne déborde pas aux bouts du domaine, et écrit ses nombres à la française ; que la FORME posée au clic est celle de WorldEdit — une sphère de taille impaire case pour case, pleine et creuse, chaque étage d'un cylindre son disque —, qu'une pyramide monte d'une marche par étage, qu'une pointe ne disparaît jamais et qu'une base garde toute sa largeur, même plate ; que toute forme est symétrique, qu'une coque a l'épaisseur demandée, ouverte ou non, qu'un dôme s'assied sur un disque plein et qu'un tore a un trou ; qu'elle se couche le long de la face visée dans les six directions, s'assied sur la face, sort d'un mur et pend d'un plafond, refuse une boîte qui n'est pas la sienne, ne déborde pas au bout du monde, garde ses proportions liées, et se prend à la lettre F ; et que le TEXTE se prend à la lettre Y ; et que le CHEMIN se prend à Ctrl+L, L restant au lasso ; et que le dégradé se prend à Ctrl+I, I seul restant le pinceau ; et que le bruit se prend à Ctrl+B, B seul restant la baguette ; des niveaux TAPÉS (`--niveaux`) : le nom coupé au dernier deux-points, une seule étoile, et ce qui ne se lit pas refusé en nommant le morceau ; et que la boîte d'un trait de RELIEF couvre ce que la surface doit ATTEINDRE — ses colonnes, de la peau jusqu'à la hauteur visée, serrées au monde — croisée à l'union recalculée à la main, hauteur de départ par hauteur de départ ; et qu'abaisser est une hauteur NÉGATIVE, zéro restant « élever », au journal comme sur le bouton de la sélection ; que le POT se prend à Ctrl+G sans prendre G, que sa portée est un cube autour du départ, serré de 1 à son plafond et coupé par le monde, que ses mots sont ceux que le moteur relit — les 96 combinaisons passent par `construire` —, et que la plus grande portée passe la garde du moteur et pèse ce que la fiche annonce, 226 Mo ; et les FIGURES : R fait le tour des cinq modes et revient à la polyligne, chacun son nom, ce qu'on tape après le premier point suit ce point — un centre attend un rayon, un coin des dimensions, une polyligne la longueur du segment —, et deux points ne font une figure qu'hors polyligne ; deux points font la figure du GÉNÉRATEUR — le point cliqué est sur l'anneau du cercle, pour chacun des 2 601 points d'un carré de 51 blocs autour du centre, le polygone à la même distance tourné vers lui —, trop loin elle se refuse, aux bouts des entiers comprise ; un rayon tapé fait le cercle et le polygone, tourné vers la souris (un sommet au nord : trois quarts de tour, en pas de 90/5 degrés), et ne fait rien en rectangle ni en ellipse ; la fiche mesure chaque figure — boîte, rayon et diamètre, côtés ramenés comme le générateur les ramène —, et rien pour une polyligne ; seul l'arc d'un MUR reste ouvert ; deux points font l'arc ou le secteur du générateur — la case cliquée dans le trait ou dans la face —, et un rayon tapé tourne l'arc vers la souris, au nord sans elle ; la fiche dit « arc » ou « secteur », l'angle ramené ; que deux clics font le tracé que SUIVRE envoie — le rectangle fermé, aplati il part ouvert, le polygone par ses SOMMETS quel que soit le réglage, le cercle, l'arc et l'ellipse par leur courbe, un polygone trop large refusé avec les mots des figures — et que la figure dessinée est le tracé du moteur au bloc près : la colonne d'écart 0 du profil se pose sous elle, sur chaque case ; qu'une polyligne retient la hauteur de chaque clic, et qu'`enrouler` fait monter un cercle (depuis son second point) ou un arc, et rien d'autre ; que la COURBE passe par chaque point dans l'ordre et suit la vraie — recalculée sous sa forme de Hermite, indépendante de celle du Chemin — à sa tolérance et un demi-bloc près, qu'elle garde peu de sommets, que des points alignés restent une ligne, que sa hauteur suit sa LONGUEUR — pente constante, mesurée sur la vraie courbe —, qu'elle se refuse avec ses mots, et jamais deux sommets pareils d'affilée sur douze mille courbes serrées tirées au hasard ; et les INITIALES d'un bloc sans icône : les deux premiers mots qui comptent, les petits mots sautés, un mot seul en deux lettres; la FORME AU HUITIÈME : symétrique en largeur et en hauteur, ses points au centre des cases jugés comme elles — pleine, creuse, ouverte —, un cube sans bord, la base d'un dôme pleine, pendu au plafond compris |
| `tf-app` plan | 17 | la vue en PLAN dans l'état : F5 y entre et en ressort sans toucher au vol, et changer de monde en sort ; sans niveau elle se centre sur ce que la SOURIS désigne, à la distance où on le voit, et ne coupe rien — sous l'œil, un bâtiment regardé de loin laissait une image vide ; sa caméra regarde d'en haut, le nord en haut, coupée au niveau, son plan proche au-dessus de tout ce qui se construit ; la coupe 3D ne vaut que cochée ; zoomer garde le point sous le curseur, glisser suit la main au pixel près, pivoter ne tourne que le cap ; les axes de l'état sont ceux de l'IMAGE ; un clic vise SOUS la coupe (le témoin sans coupe touche le toit), sans coupe la visée descend jusqu'au sol, et attraper une face part du PIXEL ; le zoom d'entrée est borné |
| `tf-app` orbite | 11 | l'ORBITE dans l'état : F7 tourne autour du bloc visé puis rend le vol là où il est, sur le plan le pivot est SUR le plan, rien sous la souris rien ne bascule, elle attend la vue 3D et traverse le plan intacte, le clavier ne vole pas, rouler approche et glisser emmène le pivot au pixel près, le double-clic choisit un autre point et se reconnaît à son temps et à sa place (trois pressions : un seul), une vue enregistrée la rend, un cadrage tourne autour de ce qu'il cadre, et la croix du pivot suit la distance |
| `tf-app` couche | 6 | la COUCHE : Page ↑ et Page ↓ la montent et la descendent — la caméra coupée au-dessus, la touche tenue qui défile —, elle s'arrête aux bornes du monde, une couche qui tombe sur un niveau le reprend, en plan elle change la coupe du plan, F8 coupe ou découvre la vue 3D, et les touches sont dans la table |
| `tf-app` elevation | 19 | l'ÉLÉVATION dans l'état : sa caméra — orthogonale, le haut du monde en haut, la droite de l'image un quart à droite du regard, l'œil À la coupe au milieu d'une couche ; zoomer garde le point sous le curseur, glisser suit la main au pixel près — par la vue et par l'état, lu sur la caméra dessinée ; le clavier glisse la façade et pousse la coupe quatre fois moins vite, Ctrl + molette d'une couche par cran ; la molette enfoncée tourne par QUARTS — seuil, reste, quatre quarts rien, cinq un, `NaN` ignoré, et un reste oublié à la sortie ; F6 depuis le vol face au cardinal le plus proche, la coupe à l'œil, cadrée sur ce que la SOURIS désigne — un mur au centre, au zoom de sa distance, un sol touché par le dessus au quart bas —, sinon sur le niveau sous le regard, au quart bas lui aussi — de tout près au zoom BORNÉ —, et le vol rendu intact ; F5 ↔ F6 se relaient par la COUPE, d'une élévation tournée et poussée comprise ; jamais plan ET élévation, sur une suite de gestes tirée d'une graine ; un clic vise derrière la coupe ; le lasso prend la couche tranchée — de près, et de loin où les rayons semés seraient plus lâches que les blocs ; Ctrl+J et Ctrl+M lisent la droite de l'image ; l'annonce nomme la façade comme Revit, article élidé compris ; les LIGNES DE NIVEAU — celles de l'image seulement, du bas vers le haut quel que soit l'ordre de la liste, à la hauteur où la caméra dessinée met les blocs du niveau, sous les quatre regards, le niveau qui porte le plan ALLUMÉ marqué, aucune en vol ni en plan ; glisser une tête : la frontière la plus PROCHE du pixel (72,4 → 72, 72,6 → 73), le plan suit son niveau et lui seul, borné, et rien hors de l'élévation ni sur un pixel `NaN` |
| `tf-app` lasso | 15 | le LASSO : ce qui est PLEIN et VU dans le contour — un voisin caché derrière n'est pas pris, une face rasante non plus, et le compte de rayons reste borné ; la profondeur borne ce qu'on prend ; l'EMPRISE rend exactement les cases du balayage sans elle ; en orthogonale alignée — plan, élévation —, les colonnes partent de la coupe ; et un contour qui remplit sa boîte redevient une boîte |
| `tf-app` outils | 183 | ce que l'ÉTAT fait des gestes : une forme qui remplit sa boîte redevient une boîte, un coin repart d'une boîte, une boîte trop grande refuse de se combiner et le DIT — sans que le compte écrase le refus, à la baguette comme au pinceau ; la baguette part du bloc visé, jamais du plan, et dit ce qu'elle a fait et le total ; les cases vont aux opérations qui prennent une forme, et la hauteur du monde suit sa version ; un trait de sélection se combine au lâcher, un trait de peinture part en UNE opération et ne commence pas sur le plan, Échap l'abandonne ; un outil de tracé allume le plan, un mur monte depuis lui et une dalle pend dessous en se fermant sur son premier point, au plafond comme au fond du monde ; un tracé refusé garde ses points ; une longueur se tape pendant le tracé, nulle ou d'un bloc elle ne pose rien, Retour efface la saisie puis les points, Ctrl et un chiffre n'en tapent pas, Entrée finit ; Échap abandonne d'abord et quitte ensuite ; un niveau porte le plan ; la case active retient le bloc en main ; et l'historique ne se recopie qu'à version neuve ; et le TYPE en main : le premier tracé d'un modèle le crée et la publication lui donne son numéro, un nom pris part sous un nom libre, un modèle que le monde a déjà est retrouvé ; des modifications en attente refusent le tracé — un nom seul non —, « Annuler » les jette, « Dupliquer » fait un type neuf ; le document qui change sous le type fait suivre les champs, sauf modifications en attente, et ne réécrit pas sous les doigts ce qui ne change pas ; un document illisible refuse le tracé ; un type employé ne se supprime pas ; l'élément visé se retire et donne son type, l'outil suivant sa catégorie ; un autre monde oublie les numéros mais garde les champs ; et un cadre décoché garde son bloc ; et le RECTANGLE : le second coin pose un mur FERMÉ, sans que le coin se couche sur l'axe ; aplati, il part ouvert ; « 5,3 » puis Entrée pose une pièce de cinq sur trois depuis le premier coin, vers la souris ; une virgule hors rectangle ne sépare rien et le dit ; un rectangle refusé garde son premier coin ; la bascule refuse de jeter une polyligne commencée ; une lettre prend l'outil ET passe dans son mode, et changer d'outil abandonne le tracé ; et les OUVERTURES et les TOITS : une porte se pose centrée sur la case visée, le pack refuse une porte qui n'en est pas une et coche « relier » pour une vitre, et le type en main suit le document ; un toit pose ses marches sur le plan et son débord dessous, son sens suit l'emprise — le faîtage dans la longueur — sauf choix, des « escaliers » que le pack ne connaît pas à cinq formes sont refusés en gardant le premier coin, ses pignons décochés gardent leur bloc ; un autre monde oublie les numéros de TOUS les types en main ; et le FILAIRE du toit, debout pendant le tracé, monte exactement à la hauteur du rendu du moteur, son emprise se montre fermée, et le bord haut d'un appentis est à l'opposé de son bas ; et la SCULPTURE : un bouton, un geste, une opération — ajouter pose le bloc en main, creuser peint de l'air, lisser emporte les réglages de la fiche —, sur les cases du trait et en une commande ; relâcher l'autre bouton ne finit rien ; chaque geste a une opération qui prend une forme ; ajouter suit la case où l'on POSERAIT et seul commence sur le plan, creuser et lisser y refusent en le disant, et creuser s'y suspend ; que le mètre pose, FIGE puis recommence, ne mesure pas le ciel, s'efface au clic droit et à Échap — après le geste en cours —, garde une mesure figée d'un outil à l'autre, oublie celle d'un autre monde, et que son calque colore le trait selon son axe ; que la FORME se pose et se creuse par ses CASES — gauche « poser » ou « ajouter » le bloc en main, droit « peindre » de l'air —, refuse le vide et ne creuse pas le plan en le disant, garde les proportions des tailles liées en changeant de forme, et que son calque montre les deux boutons — l'ambre pour poser, le rouge pour creuser, rien à creuser sur le plan —, couvre chaque case qu'un clic écrirait pour chaque forme et chaque face, et pend sous un plafond comme les cases ; que le CHEMIN pose un nœud par clic — devant la face visée, ou dedans pour creuser —, refuse un nœud répété et s'arrête à son plafond en le disant, se pose à Entrée en une commande et se reprend, retire son dernier nœud au clic droit, s'abandonne à Échap, lâche ses nœuds au changement d'outil, et qu'en Édition ses nœuds DORMENT — ni Entrée ni Retour arrière n'y touchent, et rien ne s'affiche ; et que son aperçu suit la souris et ne se refait que si un nœud ou la fiche change ; et que le DÉGRADÉ pose son départ puis peint depuis l'arrivée posée à la PRESSION, figée pendant le trait, qu'une arrivée tenue ne bouge plus, que droit et Échap — en main seulement — oublient les points, que ce que le moteur refuserait se refuse avant le trait, qu'« Appliquer à la sélection » emporte la forme libre, que l'aperçu suit le curseur puis se fige, et que ses graduations tombent là où le MOTEUR change de bloc ; et que le BRUIT peint un trait en une opération sur ce qui est bâti, avec ses paramètres FIGÉS à la pression — un clic droit pendant le trait n'y change rien —, que le droit tire le motif suivant et revient au premier après le dernier, que ce que le moteur refuserait se refuse avant le trait, qu'« Appliquer à la sélection » emporte la forme libre, que l'aperçu est le choix du moteur point pour point, centré sur la sélection et élargi pour quatre motifs, et qu'il ne se refait que s'il le faut — la répartition quand le bruit change, la tranche quand la sélection ou la graine bouge ; et l'ÉLÉMENT CHOISI : Ctrl + gauche avec un outil d'élément choisit l'élément visé et le vide le lâche ; ses champs attendent « Appliquer », la commande porte EXACTEMENT les champs, un décalage se compte depuis le document et un pas qui sortirait des coordonnées ne bouge rien — sur chaque axe —, une ouverture ne se déplace pas ; le rechoisir garde ce qu'on y a tapé, en choisir un autre l'oublie et le dit en bon français ; il suit le document sauf modification en attente, et disparu il se lâche en le disant à la suite du compte rendu ; Échap abandonne le tracé avant de le lâcher ; on ne choisit que ce qu'on regarde ; la fiche refuse par la règle du moteur, et l'ambre n'attend que ce qui se ferait ; la vue montre la boîte bleue du document et l'ambre des champs, aux cases près ; « Sur le niveau » pose comme le tracé ; et son type se prend en main ; le POT part DEVANT la face au gauche et DU bloc visé au droit, la face donne le plan d'« à plat », le compte demandé part avec lui ; il refuse le vide, le plan (à remplacer) et le dehors du monde en le DISANT ; sa portée ne se montre qu'avec lui, et c'est la boîte que le geste lira ; une fuite se marque en ROUGE avec son sens, et s'efface à la prochaine écriture, à un autre remplissage ou à Échap — un échec qui n'écrit rien la laisse; la NOMENCLATURE : numérotée — seule la dernière demandée se montre, et ratée elle garde la liste d'avant —, périmée quand ce qu'elle recense change, oubliée avec le monde ; les FIGURES : pour le mur, la dalle et le toit, en ellipse, en cercle et en polygone, le second point envoie la figure du générateur, et le rendu du MOTEUR est la figure colonne pour colonne pour la dalle, son bord en 8-voisinage pour le mur, une surface qui la couvre pour le toit ; un rayon se tape pour un cercle et un polygone — zéro se refuse en gardant le centre —, une ellipse en deux dimensions vers la souris ; une virgule en cercle ne sépare rien et le dit ; Entrée pose la figure vers la souris ; trop grande, elle garde son premier point ; R fait le tour des modes en gardant le point posé ; la barre d'état dit les deux clics de la figure — pas des « sommets » —, pour le mur, la dalle, le toit et le volume, et la légende de l'outil partout ailleurs ; et l'aperçu d'un mur en cercle est deux anneaux, au pied et en haut, sans poteau, et un toit en cercle ne montre rien au-dessus ; l'aperçu d'une figure de dalle est EXACTEMENT la figure, plus son rayon ou sa boîte pâle et le carré de la case visée — une ellipse aplatie, un segment tracé une fois et sans boîte ; un point, rien que sa case ; un rayon tapé refusé — zéro, ou trop grand — est oublié avec son refus, le centre gardé ; l'aperçu d'une POLYLIGNE de dalle de même, trait pour trait : ses côtés en ambre, l'élastique seulement s'il y a une distance à couvrir, la fermeture légère dès trois points, la case visée ; et les couleurs du tracé sont écrites en clair, pas recalculées ; l'ARC part ouvert pour un mur — sans la case de sa corde — et en secteur pour une dalle, que le toit couvre, et R le propose après le polygone ; un rayon se tape pour un arc ; l'aperçu d'un mur en arc n'a pas de corde, celui d'une dalle se ferme ; et SUIVRE : la sélection balayée le long du tracé cliqué — fini ouvert au dernier point ou à Entrée, fermé au premier —, avec le comptage et la graine du projet, sous la FORME de la sélection, la longueur commencée partie avec lui ; sans profil, ou un profil que le tracé ne longe pas, rien ne part, avec les mots du moteur, et le tracé reste ; l'aperçu prolonge le tracé jusqu'à la souris, un seul point n'est rien, et rien sous un autre outil ; la bande se lit à droite du sens de marche et au-dehors d'un cercle, se mesure une fois par tracé et par sélection et se plafonne au plus juste ; une figure part telle que le moteur la parcourt, l'arc ouvert ; les bords de la bande sont ceux du champ du moteur sur huit tracés, un trait à chaque bout d'un tracé ouvert et aucun autour d'une boucle ; et à l'intérieur d'un virage serré, le coin reste au bout du tronçon le plus court ; que changer de couche entre deux clics fait MONTER le tracé, qu'un cercle s'enroule depuis le point cliqué — l'aperçu est le clic —, qu'un arc monte en un tour et qu'un polygone reste plat ; que les bords d'une bande qui monte sont relevés par le champ, l'hélice d'un seul tenant, et que les bouts d'un arc qui monte restent à leur hauteur ; qu'un tracé en COURBE part par la courbe de ses points — ouverte, fermée sur le premier, toujours fermée pour une dalle ou un toit —, que l'aperçu EST la courbe qui partira, recalculée seulement quand la souris change de case, qu'Entrée finit sans prendre la souris, que Suivre la longe en montant avec ses points, la vue relevée, et que de la polyligne à la courbe les points restent |
| `tf-app` bibliotheque | 18 | la BIBLIOTHÈQUE de plans sur un vrai dossier temporaire : la liste montre ce qu'un outil sait relire, sous-dossiers compris, sans fichier caché ni temporaire d'écriture, dans un ordre TOTAL ; une bibliothèque absente est vide ; les plafonds de plans et de profondeur tronquent et le DISENT, exactement au plafond rien ne l'est ; un lien vers un dossier ne se descend pas, un lien vers un fichier se montre ; chaque mot cherché doit se trouver dans le chemin, sans casse ni accent ; un nom range dans ses sous-dossiers sans jamais sortir de la bibliothèque, ni s'y cacher ; et ce que l'état en fait : Ctrl+P ouvre le rangement sous le nom du fichier d'origine, Entrée range avec la version du PRESSE-PAPIERS, un nom refusé garde le rangement ouvert, Échap le referme, et choisir un plan l'importe |
| `tf-app` texte | 27 | le TEXTE en blocs : un « H » fait EXACTEMENT sa hauteur, dans chaque police et à chaque taille ; une case est pleine à la MOITIÉ, mesuré sur des barres droites et sans recalculer de couverture ; l'alignement translate le même dessin d'une ligne ou d'une demi-ligne, à la case près et sur les deux parités ; les lignes s'empilent au-dessus de la dernière ; un caractère absent se NOMME, une fois chacun et dans l'ordre ; le vide, le démesuré et le trop lourd se refusent AVANT d'allouer, exactement au plafond rien ne l'est ; le contour garde le bord ; les arêtes se fusionnent sans traverser un coin ; le raster ne se refait que si le DESSIN change — compté — et le raster refait est bien celui qu'on lit ; sur les six faces, en posant et en gravant, le texte se lit à l'endroit, croisé à `Camera::projeter` ; vu à l'horizontale, le regard décide ; poser sort de la matière, graver y entre ; la case du curseur porte le pied du texte ; les cases suivent le raster et s'arrêtent au monde ; les coins bordent les cases sur les six faces ; gauche écrit, droit grave, et ce qui ne s'écrit pas le DIT ; et l'aperçu borde les lettres posées, résumé à sa boîte au-delà du plafond; AU DEMI-BLOC : quatre demi-cases font exactement une case sur un mur, un sol et en gravure, l'aperçu aussi ; une demi-case est un quart de face du bon côté de chaque axe ; l'outil écrit en « Poser en formes » au demi-bloc et grave au bloc |
| `tf-app` chemin | 32 | le CHEMIN : une droite passe case pour case par le segment discret ; une Catmull-Rom CENTRIPÈTE passe exactement par chaque nœud — croisée à la forme d'Hermite de Yuksel, écrite à part —, une Bézier par ses deux bouts seulement, et toutes ne dépendent pas du sens du tracé ; une chaînette pend de sa flèche ANALYTIQUE, se dresse en arche, refuse ce qui la mènerait hors des bornes ; chaque nœud atteint l'est EXACTEMENT et reste dans le trait ; une boucle se referme, et recliquer le premier nœud n'y change rien ; le trait est d'un tenant et mince ; le tube rond est la capsule, en entiers ; à plat, le stade sur le plat, UN bloc par colonne sur une pente douce et d'un tenant sur une raide ; le tube rangé par morceaux et par rangées est EXACTEMENT le tube jugé case par case — au grand rayon compris, sur deux segments trouvés par le calcul — et chaque case n'y passe qu'une fois par segment ; un segment nul est une boule ; les plafonds se disent avant d'allouer, et l'aperçu garde ses nœuds sous son propre plafond; le TUBE AU HUITIÈME : symétrique autour de son axe, le trait d'une case plein, même en biais, et rien au-dessus du plafond du monde |
| `tf-app` symetrie | 19 | la SYMÉTRIE dans la coque : le nœud sous la souris tombe SUR la face visée, à l'une de ses neuf positions — milieu, milieux d'arête, coins —, pour les six faces et des deux côtés de l'origine, rangé par quart de bloc, et s'écrit en blocs, demi-blocs compris ; le réglage ne donne de symétrie qu'avec un nœud allumé qui répète quelque chose, et une ERREUR quand il ne tient pas ; le nombre d'exemplaires est celui du groupe ; Ctrl+R saute le quart de tour là où il ne tiendrait pas, en le disant, Ctrl+M fait le tour des miroirs ; un réglage tapé se lit ou se refuse en nommant ce qui ne va pas ; Ctrl+E prend l'outil, le clic pose le nœud et l'allume, le droit le retire en gardant les miroirs, un nœud qui ne tiendrait pas n'est pas pris ; Ctrl+R et Ctrl+M règlent la symétrie EN MAIN et tournent la sélection sinon ; un geste d'outil part enveloppé, sa commande intacte, « Appliquer à la sélection » jamais ; CE QUE L'APERÇU PROMET, LE GESTE LE FAIT : chaque outil du rail fait son geste, symétrie allumée puis éteinte — un outil annoncé répété part enveloppé autour de la commande qu'il enverrait seul, un élément typé part nu, et un outil répété dont le test ne connaît pas le geste le fait rougir ; et un réglage cassé REFUSE le geste au lieu de le poser seul ; l'image du bloc visé est le contour de la case que le moteur écrira, croisé à `Symetrie::case` ; pas d'images pour ce qui ne se répète pas ; un aperçu trop lourd se réduit à sa boîte — le plafond compte les segments des IMAGES, à un segment près, avec un miroir comme avec trois images ; et la symétrie se dessine — nœud, plans, axe, cercle cranté, jaune allumée, grise éteinte |
| `tf-app` vues | 26 | les VUES ENREGISTRÉES : la règle d'Axiom pas à pas — une vue retient où on la QUITTE, reprendre celle où l'on est ne retient rien, une épinglée ramène toujours à son épingle, même recliquée sur place ; une vue neuve prend le premier nom libre, à la casse près, jamais au-delà du plafond ; un nom se vérifie (blancs du bord, une ligne, 32 CARACTÈRES — 96 octets de hangeul passent —, pas de doublon à la casse près) ; retirer ne change jamais de vue sous la main, sauf l'active, qui passe à sa voisine de gauche (de droite pour la première), et la dernière reste ; déplacer pose à la place DITE pour chaque départ, arrivée et active, et l'active reste la même VUE ; le fichier rend les vues AU BIT PRÈS — −0, sous-normaux, `f32::MAX`, les deux bornes du plan de référence, des noms à espaces, accents et hangeul, des fins de ligne CRLF — et refuse chacune de trente et une fautes prises une à une sur un fichier par ailleurs valide ; coupé à n'importe quel octet, il ne se relit pas ; le fichier vit À CÔTÉ des séances, sous leur clé, et SURVIT à une séance qui s'efface en se fermant ; illisible il part de côté intact, inaccessible il reste où il est et rien ne s'écrit par-dessus ; dans l'état : Ctrl+T puis Ctrl+1 ramène l'IMAGE entière (vol, plan, référence, coupe), le niveau actif suit le plan, une vue absente le dit, chaque geste dit ce qu'il a fait et marque les vues à écrire — sauf un refus ou un retour sur place —, un autre monde repart de sa principale, rouvrir reprend la vue active, et en partant la vue active retient où l'on est ; et une vue retient une ÉLÉVATION (centre, zoom, regard) — fichier en version 3, qui porte aussi l'ORBITE, les versions 1 et 2 toujours lues, un regard ou un zoom hors bornes refusé, jamais plan ET élévation dans la même vue, et un œil qui n'est pas exactement derrière son pivot refusé |
| `tf-app` gamme | 25 | l'ASSISTANT DE DÉGRADÉ : chaque case libre prend le plus proche de sa cible — croisé à un classement par force brute —, et le milieu du noir et du blanc est le gris de clarté moitié (99, ni 128 ni 188) ; les filtres ne trient que ce qui est PROPOSÉ, une épinglée les passe et guide, une épinglée sans couleur ne guide rien ; hors des ancres la cible est la voisine ; « suivant » suit l'ordre des écarts et deux couleurs égales se départagent par le nom ; les bandes fusionnent les suites, la barre prend les deux bouts et répartit le reste ; une liste se répartit du premier au dernier, et redimensionner garde les épinglées à leur place relative sans rien perdre ni mélanger — sur CHAQUE rangée de 2 à 9 cases vers 2 à 12 ; une rangée se tape, bornes comprises ; dans l'état : la rangée ne se résout que si elle ou la table change (compté), le champ s'épingle en le quittant et reprend l'ancien s'il est refusé, une case libre tourne, s'épingle et se prend en main, et la rangée part au dégradé — qui la compile —, au bruit et dans la barre, ou repart des blocs d'un peintre en gardant ses cases et ses filtres |
| `tf-app` melange | 6 | la PALETTE d'un mélange, pure : un bloc ne figure qu'une fois, la molette reste entre un et le plafond, les parts font le tout ; « Assortir » propose le cube opaque le plus proche en OKLab de la moyenne PONDÉRÉE — trois rouges et un bleu font un magenta, un rouge et trois bleus un violet —, jamais ce qui y est déjà (nom court compris), toujours le même pour le même mélange, et rien sans une couleur connue |
| `tf-app` vignettes | 3 | la table d'icônes de la coque : la clé d'un bloc est son NOM (sans état, avec son espace de noms), une GÉNÉRATION par table partagée par ses clones, et des icônes dessinées en fond que l'on peut attendre, les mêmes qu'en direct |
| `tf-app` notes | 26 | les NOTES : la pointe est au milieu de la face, la face vient de la case d'avant ; un texte se vérifie — une ligne, sans tabulation, 80 CARACTÈRES et non 80 octets, rogné, U+0085 ôté en bord et refusé au milieu —, un décalage se borne, l'arrondi au plus proche ; poser, retirer, changer, déplacer, 200 notes au plus ; le fichier rend les mêmes notes au bit près, CRLF compris, et au moindre doute ne se relit pas — vingt-trois fautes, une à une, et un fichier coupé à chaque longueur ; il vit à côté des séances, sous leur clé, et survit à une séance effacée ; dans l'état : la note se pose sur la face visée et sa flèche retombe sous la souris, rien ne se pose sur rien ni sur le plan de référence, le clic droit retire celles de la case visée, choisir puis changer le texte — un clic sur une étiquette ramène en Conception même quand la Note y était restée l'outil —, retirer garde le choix sur la même note, glisser, rouvrir un monde reprend ses notes sans rien laisser à écrire — ni par-dessus un fichier qu'on n'a pas pu lire — et un autre repart sans ; le relevé met chaque pointe où la caméra la met — croisé à `projeter` —, la coupe ôte ce qu'elle ôte sur la POINTE ; une note derrière un bloc est CACHÉE — croisé à un témoin qui échantillonne le segment de l'œil à la pointe au cent-millième —, la coupe la découvre si elle ôte le bloc, pas s'il est tranché, et au-delà de la portée on ne l'affirme pas ; en plan, un toit cache sur toute la profondeur du plan et le niveau le coupe ; le relevé ne lit que la ligne de vue de chaque note, COMPTÉ : rien hors de l'image, rien au-delà du premier bloc, rien quand elles sont cachées |
| `tf-app` navigateur | 24 | le NAVIGATEUR DE PROJET : l'arbre dit ce que le monde porte — niveaux, vues, un rameau par catégorie de types avec les éléments de la dimension vue, composants et leurs instances, notes — et rien d'autre : une rubrique vide disparaît, un élément d'une autre dimension n'y est pas ; la ligne courante est celle qui est EN SERVICE (le niveau du plan allumé, la vue active, le type en main, le composant, la note choisie) ; la recherche lit chaque mot, sans casse ni accent, dans la ligne ET ce qui l'englobe ; un clic mène où il dit — un niveau ouvre son plan comme F5, une vue y ramène comme son onglet, un type ou un composant passe en main avec son outil — et ce qui n'existe plus ne bouge rien et le dit ; un élément MONTRÉ est entier dans l'image, en vol sous quatre caps, en plan sous deux caps et deux proportions — au niveau dont la coupe le laisse voir et qui le PORTE, sinon un plan posé à sa base, la fenêtre haute entre deux étages comprise —, en vol coupé par la même règle, en élévation devant la coupe et rien devant lui ; une note se montre de son côté — sur chacune des six faces, l'œil au-delà de son plan et sa pointe au centre —, une instance de la dimension vue ; ce qui se montre est AU CENTRE et tient les quatre cinquièmes de l'image (`1 / MARGE`), en plan comme en élévation, la largeur ET la hauteur ayant serré ; une image sans proportions (NaN, infini, zéro, négatif) cadre comme un carré, caméra finie ; un quart de tour entamé ne s'achève pas sur la vue montrée ; le plan ne descend à un niveau que si la boîte atteint sa DALLE, un niveau tapé sous le fond du monde porte le plan au fond et s'y reconnaît ; une rubrique de types porte le nom de sa catégorie ; le cadrage lit les proportions de la DERNIÈRE image ; et en orbite, l'élément montré devient le pivot |
| `tf-app` relief | 17 | le RELIEF dans la coque : chaque bouton part par son geste — gauche élève, droit abaisse de la hauteur de la fiche, Ctrl + gauche aplanit à la hauteur PRESSÉE, que la fiche retient —, une hauteur nulle ne commence rien, et le plan de référence ni le ciel ne commencent un trait, en le disant ; la fiche part des défauts des DEUX opérations, et ses nombres se lisent comme le moteur les lira — serrés aux bornes, un `i64` démesuré compris ; « Élever, Abaisser, Aplanir la sélection », comme « Appliquer à la sélection » de la pente, prennent la sélection et sa forme ; la PENTE pose le départ puis met en pente depuis l'arrivée, ses points FIGÉS à la pression ; l'arrivée tenue ne bouge plus ; droit et Échap oublient ; une pente impossible se refuse AVANT le trait, avec les mots du moteur ; l'aperçu suit le curseur, pâle, puis se fige, et montre pendant un trait les points du trait ; la brosse se montre là où le trait commencerait ; et la couleur du trait est celle du pinceau de sculpture qui fait la même chose |
| `tf-app` axe | 8 | AUTOUR D'UN AXE dans la coque : l'aperçu ne paraît qu'avec son opération ET une sélection, lu par le catalogue ; chaque copie du réseau a sa boîte — exactement ses douze arêtes, tournées comme `Rot90` —, et moins d'un tour finit au bout de l'angle ; la révolution balaie le rayon de la case la plus proche et de la plus loin, d'où qu'on regarde le profil, part de sa direction, tourne dans le sens horaire, et pose ses bouts en bas ET en haut ; un arc ne fait jamais plus de quatre degrés par trait, sans un trait nul ni doublé ; la torsion montre sa couche du haut et l'hélice de chaque coin |
| `tf-app` tampon | 10 | le TAMPON, pur : un numéro de tirage se rejoue à l'identique et deux numéros tirent autre chose ; un plan tombe selon son POIDS, jamais s'il ne pèse rien ; les orientations tombent à parts égales parmi celles que le réglage demande, et sans hasard c'est celle qu'on a choisie ; plan et orientation ne se tirent pas l'un l'autre (huit couples à un huitième) ; la taille d'un plan tourné est la boîte de ses cases tournées ; il se pose CONTRE la face visée, centré sur elle, et ce qui ne tient pas ne se pose pas ; le repère en L distingue deux orientations qui n'envoient pas les cases au même endroit, bras égaux compris ; un doublon et le seizième plan de trop sont refusés en disant pourquoi ; et la suite des tirages est FIGÉE d'une version à l'autre |
| `tf-app` extruder | 16 | l'outil EXTRUDER : la face visée est celle qui regarde l'œil, rien hors de l'outil ni sur le plan ; elle ne se relit que quand elle peut avoir changé — la même case vue d'un autre côté, un autre mur la relisent ; glisser puis relâcher avance de ce que montre la souris, une face immobile reste en main et les chiffres décident, un nombre tapé garde le sens du geste, un geste démesuré s'arrête à la borne ; le droit avance ou recule d'une couche, ou abandonne ; Échap, un autre outil ou l'autre mode lâchent la face, un clic sans face n'attrape rien, X choisit l'extrudeuse ; le critère décide ce qui fait la face sur la scène, et la face lue sur la scène avance dans le monde ; et qu'une face tenue garde SA vue |
| `tf-app` volume | 43 | le VOLUME, le pousser-tirer de SketchUp sur une face tracée : tirer d'une couche est la case voisine et pousser d'une couche la case qui porte la face, sur les six faces ; N couches sont N cases collées à la frontière, serrées sans déborder au bout des entiers ; le repère du dessin est celui du générateur sur les trois axes, et la case visée est celle où le rayon COUPE le plan, croisée à l'ancre sur 1 800 rayons ; le CONTOUR est le bord de l'union des cases, recalculé arête par arête sur 700 faces — trous, morceaux, contacts par un coin, faces tracées par la règle du générateur —, un côté droit en UN segment, même au bout des entiers ; et le geste : le premier point fixe le plan, le premier ou le dernier repris ferme la face et la compte ; la souris la tire ou la pousse — l'ancre posée SUR le plan, le glissement mesuré le long de la normale —, relâchée elle part, immobile elle reste en main et un clic le DIT ; les chiffres tapés gardent le sens de la souris, et ni la souris ni un nombre ne passent le plafond ; sur un mur elle se trace en (z, y) ; ce qui sort du monde se rogne, s'y refuse ou reste en main, et un refus est celui du générateur, phrase comprise ; le droit rouvre puis retire, Échap abandonne, l'Édition rouvre, un autre outil lâche — le réglage reste ; en rectangle deux coins ou « 5,3 » la ferment ; « garder » ne remplit que l'air ; le plan fixé se vise derrière ce qui le cache, et dans le vide le plan de référence ; l'aperçu borde les cases que le fil rangera, et le fil range le prisme par la même règle ; l'aperçu DIT ce que le geste fera — la face blanche, appuyée tant qu'elle n'a pas bougé, l'arrivée et une arête droite par coin en ambre pour tirer, en rouge pour creuser — et, en traçant, montre exactement ses traits : les côtés posés, l'élastique et la fermeture, plus pâles, jamais un trait de longueur nulle ni une fermeture avant trois points, le rectangle comme quatre côtés, un seul aplati, aucun sur le premier coin ; avant le premier point, le carré de la case visée sur la face, du côté où elle regarde ; un clic sans rien dessous et Entrée sans point le disent ; le nom au journal, le compte et la graine partent avec la commande ; une FIGURE ferme la face d'un clic — un cercle de rayon 7 sur le sol compte les cases du disque, rouvert il revient à son PREMIER point et Entrée vaut le clic ; un polygone de cinq côtés sur un mur, poussé de deux couches, est exactement deux fois sa face —, refusée elle garde son premier point, au-dessus du monde comme trop grande ; et en figure, l'élastique EST la figure : le rayon pour un cercle ou un polygone, la boîte pâle d'une ellipse, et trop grande, seuls le rayon et le carré visé ; R pendant le pousser-tirer d'une face de figure prépare la figure suivante — rouverte, la face revient à son premier point, qui la sert —, refusé sur une face de polyligne, qui rouverte rend tous ses points ; la face fermée n'est plus une figure en cours ; une face qui n'a pas bougé refait la DERNIÈRE distance d'un clic ou d'Entrée — exactement ce qu'enverrait la même distance, le long de SA normale : tirée elle tire, poussée elle creuse —, jamais au relâchement du clic qui la ferme ; un refus ne devient pas la dernière, symétrie comprise, une distance tapée la remplace, Échap et un autre outil la gardent ; le bouton de la fiche attend sans elle et dit « Refaire la dernière distance » avec elle ; en arc, la face d'un volume est le SECTEUR, et trois couches en font trois fois les cases ; en COURBE, la face se ferme sur sa courbe, que le prisme envoie — par le clic ou par Entrée —, ses points cliqués marqués d'une croix, et rouverte elle rend ces points, pas les sommets de la courbe ; et qu'une face poussée garde SA vue |
| `tf-ops` executer | 15 | la boucle complète depuis un NOM : chaque opération du catalogue s'exécute vraiment, la source reste intacte, annuler rend le monde d'avant OCTET pour octet — et un `//move` qui se chevauche s'annule dans le bon ORDRE ; et peindre ne touche que ce qui est BÂTI — une poche d'air reste de l'air, tout le reste prend le bloc, case par case contre la lecture d'avant ; et « ajouter » en est le contraire exact : les TROIS airs se remplissent, rien de bâti ne bouge, et le compte annoncé est le compte réel ; et que deux passes rendent UN compte rendu — comptes additionnés, une case approchée deux fois comptée une, l'extrait et le pas de la première, le bilan d'une passe tardive gardé |
| `tf-ops` symetrie | 20 | la SYMÉTRIE : le groupe qu'engendrent les réglages se FERME — deux miroirs font le demi-tour, un miroir et le quart les huit — et chaque image est une bijection des cases, son inverse dans le groupe ; un nœud au milieu d'une arête refuse le quart de tour en le NOMMANT, au milieu d'un bloc et sur un coin non ; l'image d'une case par un miroir est la réflexion exacte autour de son plan, des deux côtés de l'origine et aux bords de `CENTRE_MAX` ; un COIN suit sa case ; une boîte a pour image la boîte de ses images, une forme libre l'ensemble de ses cases ; chaque genre de paramètre suit selon ce qu'il EST — un point comme une case, un vecteur par sa partie linéaire, une direction, une transformation conjuguée, un bloc par la règle du pack (un escalier tapé au clavier normalisé PUIS réfléchi), ce que la règle ne sait pas réécrire laissé tel quel et COMPTÉ, un bloc sans état sans rien demander à la règle ; les images aux mêmes paramètres font UNE passe sur l'union de leurs formes, bornes comprises ; et sur un vrai monde, une seule entrée de journal qu'un Ctrl+Z défait entière, la graine et le compte passés à chaque passe, le dégradé d'une image exactement le dégradé réfléchi — et une passe qui échoue à la seconde défait la première |
| `tf-ops` axe | 60 + 6 unitaires | le *Modify* d'Axiom : une trigonométrie FIGÉE au bit près, croisée à la bibliothèque à une unité près ; la rangée tirée pas à pas croisée au calcul direct ; la préimage EXACTE croisée sur 2 400 tirages, l'axe jusqu'à un milliard de blocs ; à 45° rien d'inventé ; les coffres poussés — aucun perdu, aucun doublé, un coffre sur de l'air jamais semé ; chaque refus AVANT la première lecture, et une passe qui échoue défait les autres sans laisser une écriture ; réseau, révolution et torsion annulés puis refaits sur un monde |
| `tf-ops` remplissage | 22 | le REMPLISSAGE : la diffusion rapide croisée à une diffusion LENTE, recalculée autrement, sur trois mille extraits tirés au hasard — chaque étendue, chaque face, les deux bords, des sélections qui débordent de l'extrait et des départs dehors — : la même région case pour case, le même dessus de l'eau, et une fuite est toujours l'une de celles que la lente relève ; un état ne se juge qu'UNE fois, pas une fois par case ; une salle fermée se remplit exactement de son intérieur, d'où qu'on parte ; à plat reste dans le plan de la face sans grimper sur ce qui se dresse ; une porte ouverte fait fuir et nomme la case ; sous le départ redescend dans une poche voisine et en remonte, jamais plus haut que lui ; le bassin monte jusqu'au bord de la cuve, une encoche l'abaisse et la couche qui déborde ne reste pas ; le dessus de la sélection n'est une surface qu'en bassin ; et sur un monde : la salle écrite puis annulée au bit près, le bassin qui rend sa hauteur jusqu'au compte rendu, une fuite qui n'écrit rien, les trois airs qui ne font qu'un vide, même bloc qui prend tous les états — même état, le sien —, et le fond du monde qui ne ferme rien |
| `tf-ops` recensement | 11 | le RECENSEMENT : un monde se recense comme il se COPIE, au bloc près — chunks déportés et inachevés compris — ; une section comme `Section::get` sur 400 extraits, chaque manière de compter au moins une fois ; deux entrées du même état comptent ensemble, un indice hors palette ne compte pas ; une sélection alignée ne compte rien case par case ; ce qui n'existe pas se dit à part, une charge illisible est une ERREUR |
| `tf-ops` nomenclature | 16 | des CASES aux OBJETS, ce qu'un joueur réunirait : une porte compte une fois, une dalle double deux, trois bougies trois — une, même forgée à zéro —, une torche murale une torche, un pot fleuri le pot ET la plante, une culture sa graine, une source son seau ; un `minefield:*` reste son propre objet ; le feu et les portails nommés à part ; la liste ne dépend que de son contenu ; les piles et les boîtes de shulker au plus serré ; le texte se colle dans un tableur |
| `tf-ops` catalogue | 25 | que la description et l'opération ne peuvent pas diverger : chaque descripteur se construit, construit CE qu'il nomme, et passe par un normaliseur idempotent que personne ne peut sauter ; et qu'un bloc TAPÉ — `stone`, `Minecraft:Stone`, `oak_stairs[half=top,facing=east]` — arrive au moteur sous la clé que le décodeur rend pour le même bloc, pour CHAQUE paramètre de bloc du catalogue et chaque entrée de mélange, qu'un bloc illisible est refusé en nommant l'opération et le paramètre, et qu'un mélange tapé ne se coupe pas entre crochets ; et que `MASQUES_EXACTS` dit exactement quels paramètres `construire` change en masque d'état exact — ni un de plus, ni un de moins —, avec une opération par nom qui prend les mêmes clés ; et qu'une transformation « aucune » n'est PROPOSÉE que là où elle se construit |
| `tf-world` demande | 25 | ce que la caméra demande et dans quel ORDRE : un disque et pas un carré, devant avant le dos, l'appartenance décidée sur la GRILLE et l'urgence sur la position réelle — et qu'un regard vertical classe à la distance plutôt qu'en `NaN` ; plus le groupement en LECTURES de région, qui partitionne la demande sans jamais réordonner ce que la caméra a classé |
| `tf-app` rechargement | 12 | qu'éditer une cellule STREAMÉE ne la retire pas de la scène ni n'y fait naître ce qui n'est pas chargé ; qu'un état jamais vu au bord d'une cellule qui arrive cache bien la face de sa voisine ; qu'AUCUNE édition ni AUCUNE arrivée ne recharge la zone : un bloc jamais vu étend l'atlas au lieu de tout rebâtir, les couches déjà montées ne bougent pas, chaque nom désigne SA couche, une texture plus grande AGRANDIT l'atlas sur place — y compris quand elle arrive en volant, où elle rechargeait en boucle ; et qu'un rechargement demandé PENDANT le streaming ne laisse pas de cellule fantôme inscrite à la fenêtre de résidence. ; et que l'arène des FLUIDES remplacée dessine ce qu'une rebâtie dessine — creuser au coin d'une section change la surface de sa DIAGONALE, que la croix ne remaille pas —, chaque face avec la texture de SON fluide, l'eau teinte de l'eau. Tourne sans pack : le codex est écrit à la volée, l'eau et la lave SANS élément, comme le jeu les livre |
| `tf-render` pages | 5 | le tableau par PAGES : que grandir ne déplace aucune page existante, qu'il se comporte comme un `Vec` sur une suite tirée d'une graine, qu'une case recréée vaut `vide` et pas son ancien contenu, et qu'une plage se découpe aux frontières de page |
| `tf-render` arene | 7 | les PLACES STABLES : que ce qui est dessiné — la passe de modèles rejouée comme le shader la dichotomise — est ce qu'une arène rebâtie dessinerait, après des milliers d'arrivées, de départs et d'éditions tirés d'une graine ; qu'un remplacement COMPTE ce qu'il écrit et paie ce qu'il change, pas la scène ; qu'un trou se réemploie ; qu'il y a un emplacement par lot et pas un de plus ; et que tasser ne change rien à l'image |
| `tf-app` chargeur | 10 | le FIL de chargement : qu'une région corrompue se DIT et ne libère pas le fil avant que ses cellules soient rendues ; qu'il ne fait jamais attendre l'hôte (fil témoin, attente bornée), qu'un `.mca` n'est lu qu'UNE fois par lot (source qui COMPTE ses lectures), que chaque cellule revient exactement une fois et par urgence, qu'une demande neuve remplace la périmée — attendu jusqu'à ce que CHAQUE cellule voulue soit venue, jamais jusqu'à un compte de réponses —, et que la table d'états rendue couvre bien les palettes qu'elle accompagne ; et que ce que le fil rend se relit EN NOMS comme une lecture directe, blocs et biomes |
| `tf-app` chargement | 6 | la JONCTION fil ↔ scène : que charger cellule par cellule donne EXACTEMENT la scène qu'un chargement d'un bloc donne (sur du terrain ET sur du bâti, 276 k quads), qu'une cellule qui revient vide efface ce qu'elle portait, et ce que l'intégration coûte une par une contre par lot ; et que la mémoire d'UNE section ne change rien à ce que la visée et le lasso lisent — une même fermeture qui parcourt des cases MÉLANGÉES, un saut de section presque à chaque pas, contre une fermeture neuve par case —, et qu'un mur ne se relit pas 4 096 blocs plus haut, ni à la visée, ni au lasso, ni à la pipette |
| `tf-app` pilote | 6 | la caméra qui PILOTE : qu'une région ILLISIBLE n'est lue qu'une fois sur six cents images immobiles, et que l'échec se dit ; que voler fait venir le monde, qu'une caméra immobile ne relit pas le `.mca` à chaque image (une lecture pour 326 images, COMPTÉE), qu'un vol continu charge et lâche sans recharger la zone, qu'un budget plus petit que le champ ne tourne pas à vide, et que le champ épinglé suit la caméra même quand rien n'est à charger |
| `tf-app` residence | 5 | que la MÉMOIRE est bornée : que ce que la fenêtre compte est ce que la scène porte À L'OCTET PRÈS, qu'un vol continu tient sous son budget sans jamais recharger la zone, que ce qui survit à l'éviction est quad pour quad ce qu'un chargement direct donnerait (la marge du dégagement, que rien d'autre ne voit), que corriger le poids d'une voisine n'en fait pas la plus récente, et qu'une cellule de RÉGION est pesée sur ses 32 × 32 colonnes |
| `tf-app` atelier | 3 | le maillage HORS DU FIL PRINCIPAL et son ordre : qu'un vieux travail revenu le dernier ne passe pas par-dessus un neuf, qu'un rechargement oublie ce qui était en route, et qu'une édition passe après ce qui était en route — chaque fois en forçant le retour tardif (`retarder_le_prochain_maillage`) et en comparant la scène à un maillage complet de sa grille |
| `tf-app` menage | 1 | qu'une copie de travail abandonnée par un arrêt brutal finit par partir — et qu'une séance qui édite depuis plus d'un jour NE part pas, parce que l'âge se mesure sur le fichier le plus récent et pas sur le dossier |
| `tf-app` plantage | 7 | le RAPPORT de plantage : il dit où (dans le code), quoi, et que le travail reste dans la copie de travail ; il ne s'écrase jamais (`create_new`, un rang par panique) ; il vit à côté des séances, et `TITIFORGE_PLANTAGES` le déplace ; l'échec rendu par le fil ne cite que le rapport de la MÊME panique ; la boîte d'arrêt rassure et cite le rapport ; le message se lit sous ses deux formes ; et le crochet écrit, retient puis se PLAFONNE — vingt rapports par processus, pas un de plus pour une panique qui se répète à chaque image |
| `tf-bench` fixture/build | 13 | l'échantillon reste représentatif du pack |

Trois propriétés valent d'être nommées :

- **Les tests de rendu comparent des PIXELS.** Un ombrage inversé a vécu des
  années dans `we-engine` parce qu'il était invisible sur un build gris.
- **Certains tests ne tournent que si on leur donne la donnée** — le pack réel
  (`TF_PACK=…`) et le `.mca` du moteur tiers (`TF_MCA_TIERS=…`). Un test qu'on
  ne peut pas jouer sans une donnée privée ne doit pas casser la suite de
  quelqu'un qui ne l'a pas, mais il doit EXISTER.
- **Deux passes sur le même chunk s'annulent À L'ENVERS.** Chaque correctif
  est gardé par l'empreinte de l'état qu'il attend ; `//move` repasse sur les
  chunks que source et destination ont en commun, et rejouer ses correctifs
  dans l'ordre d'enregistrement fait échouer le second sur `Divergence`. Le
  sens est donné une seule fois, par `Entree::a_annuler`, et le test de
  `deplacer` le prouve — aucune opération simple ne repasse deux fois sur un
  chunk, donc rien d'autre ne pouvait le voir.
- **Les tests de `coffres` ont été vérifiés PAR MUTATION.** Quatre pièces de la
  chaîne ont été cassées une par une — la copie ne ramasse plus, le collage ne
  pose plus, l'orphelin n'est plus détecté, la rotation ne déplace plus les
  cases — et on a exigé qu'un test tombe à chaque fois. La quatrième
  (« une entité posée s'AJOUTE au lieu de remplacer en place ») ne tombait
  d'abord chez personne : c'est la fixture qui était trop clémente, ses `y`
  croissant dans l'ordre du fichier. Un test vert ne dit rien tant qu'on n'a
  pas vu ce qui le fait rougir.
- **L'AUDIT de fin de phase a trouvé quatre trous, tous du même genre.** Les
  formes (sphère, cylindre, pyramide, murs, faces), le comptage, la graine et
  l'accrochage à la POSE étaient écrits, testés, offerts par la ligne de
  commande — et inatteignables depuis l'interface : trois réglages câblés en
  dur dans un bouton, et une fonction que seuls ses propres tests appelaient.
  « Déclaré, branché, testé — et inatteignable » ne se referme pas une fois
  pour toutes ; il se rouvre chaque fois qu'un hôte nouveau n'expose pas ce que
  le moteur offre. Quatre mutations le tiennent maintenant fermé.
- **L'accrochage du pousser-tirer aussi, et c'est lui qui a le plus appris.**
  Quatre mutations, TROIS survivantes au premier tour. La première disait que
  j'avais écrit du code mort : les deux axes verrouillés « parce qu'une face ne
  bouge que le long de sa normale » n'avaient aucun effet, puisqu'on ne relit
  que l'axe de la face. Ils sont partis. Les deux autres disaient que la
  FIXTURE ne séparait pas les cas — tous mes tirages visaient la face EST, donc
  le signe d'une face négative pouvait être faux sans que rien ne rougisse ; et
  la tolérance nulle n'était vérifiée que sur un tirage qui ne tombait sur
  aucune référence, donc la garde pouvait disparaître. Deux tests de plus, et
  les trois tombent.
- **Le pousser-tirer aussi.** Huit mutations : la garde de colinéarité ramenée
  à zéro pile, le tirage tronqué au lieu d'arrondi, un signe faux dans la
  projection, la tranche décalée d'un bloc dans les deux sens, une tranche
  rendue pour un non-changement, le tirage qui cumule, la tranche remplacée par
  la sélection entière, et « pousser » qui ne retire plus la matière. Une
  neuvième a SURVÉCU, et c'est noté dans le code : remplacer le refus d'un
  rayon colinéaire par un `unwrap_or(0)` ne fait rougir personne, parce que
  `agrandir` rend faux sur un non-changement et fait sortir au même endroit.
  Le refus reste — sans lui, le geste dépendrait de ce que `agrandir` décide
  d'un zéro, qui n'est pas une promesse faite là.
- **Le fil moteur aussi.** Six mutations : `recevoir` qui bloque, le compteur
  d'en-vol qui ne retombe pas, `annuler` qui prend le mauvais sens, une
  opération sans effet annoncée comme faite, la forme perdue en route. La
  première a d'abord fait PENDRE la suite au lieu de la faire rougir — un test
  qui pend ne dit pas ce qui ne va pas, il dit seulement qu'on a attendu. Le
  test tourne donc dans un fil témoin avec une attente bornée, et la même faute
  sort maintenant une phrase.
- **L'exécuteur et le rejeu aussi.** Six mutations : `//hollow` qui ne pose
  plus d'air (donc ne change rien), `//stack` qui avance d'un bloc au lieu de
  la taille de la sélection, le rejeu qui ignore l'empreinte de garde, le rejeu
  qui prend les correctifs dans le sens d'enregistrement, le lissage qui ne
  déborde plus sur Z, la forme ignorée. La quatrième a d'abord SURVÉCU : tant
  qu'une opération ne touche chaque chunk qu'une fois, les deux sens rendent le
  même ensemble et seul l'ORDRE diffère. Il a fallu un `//move` dont la source
  et la destination se chevauchent — c'est le seul motif qui les sépare, et
  c'est la leçon déjà écrite dans ce dépôt, re-payée à l'identique.
- **Le catalogue d'opérations aussi, et son formulaire.** Cinq mutations sur
  `tf-ops/catalogue` (la normalisation sautée, un bras de `match` recopié,
  `//replace` qui perd son masque, l'inconnu ignoré au lieu d'être refusé, un
  serrage sans borne basse) et cinq sur la coque (le mélange sans champ, la
  conversion silencieuse du mauvais genre, les paramètres d'une opération qui
  survivent à un changement d'opération, `//hollow` qui n'annonce plus ce
  qu'il matérialise, une portée `Colonne` qui promet l'étage palette). Dix
  mutations, aucun survivant.
- **Le type de mur aussi, et sa partie la plus fine est ce que l'utilisateur
  VOIT.** Vingt-trois mutations sur le moteur (`elements.rs`, les poteaux
  de `trace.rs`), trente et une sur l'état, sept sur le fil. Trois de
  l'état ont survécu au premier tour, et aucune ne disait qu'il manquait de
  la logique : les tests comparaient les champs sous forme CANONIQUE, comme
  le fait `etat_du_type`. Or ne pas sauter une publication qui ne change pas le type
  réécrivait « oak_log » en « minecraft:oak_log » sous les doigts de
  l'utilisateur, et ne pas adopter la mise à jour revenue laissait le champ
  dire autre chose que le document — deux différences qu'aucune comparaison
  canonique ne voit. La troisième : un cadre décoché puis recoché revenait au
  DÉFAUT au lieu du bloc choisi, parce que le test ne changeait pas le cadre
  d'abord. Deux gardes redondantes sont parties au passage (une égalité de
  gabarit implique la catégorie ; un numéro absent du document est déjà
  effacé à la publication). Côté fil, la relecture a trouvé un vrai défaut :
  un nom laissé vide s'annonçait « Renommer le type « Colombage » en « » »
  alors que le moteur GARDE le nom — corrigé, et tenu par une des sept.
- **Le rectangle, les lettres et le tirage tapé : vingt-trois mutations,
  vingt-trois tests rouges au premier tour.** Elles visaient chaque garde
  neuve : le rectangle parcouru en croix, le coin qui se couche sur l'axe,
  la bascule qui jette une polyligne, le rectangle refusé qui perd son
  premier coin, un coin tapé qui ne compte qu'un bout, la virgule qui sépare
  hors rectangle ; côté tirage, le relâchement qui part toujours ou qui
  ignore une distance en attente, le signe du geste perdu, Échap qui efface
  la saisie avant de lâcher le tirage, un changement d'outil ou de mode qui
  garde un tirage orphelin ; et une lettre qui prend l'outil sans passer
  dans son mode. Aucune ne compilait pas, aucune n'a survécu.
- **Les ouvertures : trente-six mutations sur le moteur, toutes tuées, et
  onze sur la coque.** Trois du moteur ont survécu au premier tour, chacune
  pour une raison différente. « Ne pas serrer la baie au pan » passait tout :
  aucun test ne faisait déborder une ouverture — et en l'écrivant, il est
  apparu que serrer au PAN était faux aussi, puisque ses bouts sont des
  coins partagés avec le mur d'à côté ; la baie se serre maintenant aux
  JAMBAGES, et une quatrième mutation (le jambage du début oublié par les
  vitres) a exigé qu'on regarde les blocs posés et pas seulement la boîte.
  « Le décodeur accepte un mur posé après son ouverture » passait parce que
  le test, après avoir échangé les deux éléments, modifiait le MUR avec son
  aide : l'ouverture gardait un hôte disparu et se faisait refuser pour
  cette raison-là — une prémisse fausse, donc un test muet. « Le premier mur
  posé gagne » passait faute de deux murs qui se croisent. Côté coque, dix
  tuées — une au second tour : le type d'ouverture en main ne suivait pas le
  document — et une ÉQUIVALENTE, dont la ligne est partie : la fiche
  décochait « relier » pour une porte, ce que le normaliseur du moteur fait
  déjà. Deux règles pour la même chose finissent par diverger.
- **Les toits : trente-huit mutations sur le moteur, seize sur la coque, toutes
  tuées.** Deux du moteur ont survécu au premier tour. « Plusieurs amonts :
  le premier » disait une branche qu'aucune donnée n'atteint — une distance
  de Tchebychev ne croît pas des deux côtés d'une case, une distance le long
  d'un axe monte puis redescend —, et sa logique est partie, la branche
  restant totale. « Le plan de l'appentis est à l'envers » passait parce que
  les tests de l'appentis regardaient le SENS de ses marches et jamais leur
  HAUTEUR : un appentis qui descend vers ce qu'il regarde a des marches
  juste tournées et un toit faux ; le test vérifie maintenant le bord haut
  et le bord bas, dans les quatre sens. Côté coque, une survivante : cocher
  les pignons d'un toit qui n'en avait pas donnait « un bloc » — le test ne
  disait pas lequel, et la mutation donnait une BÛCHE, le défaut d'un cadre
  de mur. Il dit maintenant des planches.
- **Les tests de la coque aussi.** Cinq mutations, cinq tests rouges : le
  verrou d'axe retiré, la conversion `Face → Direction` décalée d'un axe, la
  pose qui ignore l'accroche, la visée qui n'est pas remise à zéro quand on
  ne vise plus rien, et le verdict de sélection DÉDUIT de « alignée sur les
  chunks » au lieu d'être compté. Le premier test porte en plus son propre
  TÉMOIN : il vérifie que sans le verrou la pose tomberait vraiment dans le
  mur, sinon il serait vert même si le danger n'existait pas.

---

## 2. Vérifié sur de vraies saves

C'est ce qui compte le plus : jusqu'à ces relevés, le décodeur et l'encodeur ne
s'étaient jamais mesurés qu'à eux-mêmes.

```bash
cargo run --release -p tf-ops --example verite_terrain -- <monde> <bloc>
```

On n'exige pas la même empreinte, on exige les mêmes **octets** — une empreinte
qui collerait sur des octets différents serait une collision.

| | Minefield 1.18 | Mosslorn 1.20.1 |
|---|---:|---:|
| Régions · taille | 5 · 6,2 Mo | 5 · **82,5 Mo** |
| Chunks · sections | 1 481 · 35 546 | 5 120 · **127 921** |
| `//replace`, étage palette | 71 ms · 582 861 blocs | **1 015 ms** · 7 409 907 blocs |
| étages touchés | rien 34 403 · palette 1 141 · **bloc 0** | rien 100 166 · palette 22 714 · **bloc 0** |
| mélange, étage bloc | 1 121 ms · 145 296 392 blocs | **3 706 ms · 460 876 778 blocs** |
| chunks refaits puis annulés, **octet pour octet** | 1 141 + 1 481 | 5 052 + 5 120 |
| chunks non modifiés, vérifiés **au ZLIB près** | 288 | 68 |
| **contrôles · fautes** | 15 034 · **0** | **40 756 · 0** |

**606 millions de blocs** réécrits, recompressés et annulés au bit près, sur
deux versions du format et deux mondes sans rien de commun.

Corroboration croisée : le recensement compte 582 861 blocs de terre en
dépaquetant chaque indice ; l'opération en compte 582 861 par sa palette, sans
en dépaqueter un seul. Deux chemins sans code commun, le même nombre.

### Ce que ces mondes contiennent

```bash
cargo run --release -p tf-assets --example recenser_monde -- <monde> [assets] [--zone …] [--mailler]
```

| | Minefield (plot plat) | Mosslorn (ville dense) |
|---|---:|---:|
| Blocs balayés | 145 588 224 | **503 316 480** |
| Blocs posés | 1 199 316 — **0,8 %** | 152 033 934 — **30,2 %** |
| États distincts | 1 124 | **3 602** |
| Palette d'une section | médiane 1 · moy. 1,2 · max 134 | médiane 1 · moy. **9,7** · max **215** |
| Bits par indice | 4 → 35 423, jamais au-delà de 8 | 4 → 102 718 · 5 → 8 923 · 6 → 7 683 · 7 → 2 998 · **8 → 558** |
| Posés par chunk | médiane 1 024 | médiane **31 021** · max 63 192 |

Le second monde fait enfin travailler les chemins de dépack que le premier ne
touchait jamais.

---

## 3. Performance du moteur

### L'audit : tout mesurer, puis ce qui a bougé

Chaque banc et chaque exemple du dépôt repassés sur la même machine (quatre
cœurs), puis les postes qu'ils désignaient attaqués un par un. Chaque
changement est croisé à son chemin lent ou à sa version d'avant, recopiée
dans le test, puis passé au muteur : tous les mutants sont tués, sauf un
mutant équivalent documenté (la clé du mémo des entrées de palette, privée
de son premier octet) et les gardes de coût, qui ne changent que le temps.

**Les AVANT / APRÈS sont des médianes de trois passes ALTERNÉES** du binaire
de `bf36921` et de celui-ci — jamais deux mesures prises à des moments
différents : la machine d'aujourd'hui fait `//set` en 2,27 ms là où la
section suivante, mesurée un autre jour, en annonce 1,71.

#### Ce que l'audit a désigné

| Poste | Mesuré | Commande |
|---|---:|---|
| Rendre résidente une région bâtie | 908 ms, dont **495 de décodage** sur le seul fil du chargeur | `cargo run --release -p tf-app --example residence` |
| … dont décoder les palettes | 194 ms, 180 ns par entrée — un million d'entrées pour 866 états | une sonde, retirée depuis |
| Remplacer EN COMPTANT — ce que la coque fait d'office | 27,9 ms, contre 1,2 sans compter | `cargo bench -p tf-ops --bench etages` |
| Mailler une région bâtie, sur un fil | 1 452 ms : voisinage 23,3 µs par section, gloutonne 22,8, modèles 5,7, opacité 5,0 | `residence`, puis une sonde par passe |
| Mailler une région de terrain, sur un fil | voisinage 23,9 µs par section, opacité 9,9, modèles 4,8 — pour **zéro** pose | idem |
| Mélanger, dégrader (étage bloc) | 1,04 s ; 1,08 s en plan, 2,88 s en sphère | `etages` |
| Une image de vol sur du bâti | médiane 2,31 ms, 4 images sur 400 au-delà de 8 ms, pire 18,2 | `cargo run --release -p tf-app --example vol -- --gpu synchro` |

#### Ce qui a bougé

| Quoi | Avant | Après | Par quoi |
|---|---:|---:|---|
| Décoder une région bâtie (`residence`) | 494,8 ms | **118,7 ms** (× 4,2) | les chunks sur tous les cœurs, chacun dans sa table d'états, fusionnés DANS L'ORDRE (`lecture::sections_de_si`) ; et les octets d'une entrée de palette déjà vue ne se réanalysent plus (`Interner::etat_des_octets`) |
| Décoder une région de terrain | 118 ms | **48,3 ms** | idem |
| Renuméroter une cellule sur le fil du chargeur | 48 ms par région bâtie | **5 ms** | une table par identifiant au lieu d'un hachage de texte par entrée (`chargeur::resserrer`) |
| Remplacer en comptant | 27,9 ms | **13,5 ms** (× 2,07) | le compte sur les mots packés, seize cases à la fois (`Section::compter_marquees`) |
| Mélanger (étage bloc) | 1 040 ms | **721 ms** (− 31 %) | le rang du seuil COMPTÉ sans branche, et le compte des cases changées aussi — bit pour bit, empreinte figée |
| Dégrader, en plan | 1 075 ms | 870 ms (− 19 %) | une section dans une bande PURE prend l'étage section, palette ou complément (`Plan::uniforme_sur`). Sous le seuil de 25 %, mais les passes ne se recouvrent pas (1 072–1 076 contre 867–879) |
| Dégrader, en sphère | 2 878 ms | 2 677 ms (− 7 %) | idem — non annoncé |
| Mailler une région, un fil (`cargo bench -p tf-mesh`) | 178,3 ms | **101,0 ms** (× 1,77) | voisinage par bandes, opacité sans branche, gloutonne par bits posés, modèles sautés sur une palette qui n'en porte pas |
| … en parallèle | 46,1 ms | **26,2 ms** | idem |
| … un océan | 75,2 ms | **37,1 ms** | idem |
| … une section bruitée / une salle décorée (GPU) | 215 / 38,1 µs | **98,4 / 28,5 µs** | idem |

Et ce que l'application en voit, par les deux exemples qui la rejouent :

| Quoi | Avant | Après | Commande |
|---|---:|---:|---|
| Rendre résidente une région bâtie | 908 ms | **361,5 ms** (× 2,5) | `cargo run --release -p tf-app --example residence` |
| … une région de terrain | 245 ms | **91,1 ms** (× 2,7) | idem |
| Mailler une région bâtie, sur un fil | 1 452 ms | **829 ms** | idem |
| Le build de 12,6 M de blocs, décor 55 %, tout compris | 471 ms | **265 ms** | `cargo run --release -p tf-mesh --example mailler_build` |
| … ses modèles en instances | 113 ms | **62 ms** | idem |
| Une image de vol sur du bâti | 2,31 ms, 4 / 400 au-delà de 8 | 2,41 ms, 3 / 400 — inchangé | `cargo run --release -p tf-app --example vol -- --gpu synchro` |
| La chaîne d'édition complète, une région | 99,8 ms | 106,5 ms — dans le bruit | `cargo bench -p tf-ops --bench edition` (A/B alterné) |
| … sa phase de balayage et décodage | 28,5 ms | **23,1 ms** | idem |

La chaîne d'édition clone la table d'états par tâche (`map_init`), et le
clone emporte maintenant le mémo des entrées de palette : l'A/B dit qu'il
ne coûte rien de visible, et le vider au clonage ne gagnerait rien — le
clone le réapprendrait, ce qui coûte plus qu'une copie.

`mailler_build` passe maintenant par `Grille::voisinage`, peau horizontale
comprise : ses quads gloutons tombent de 629 068 à 516 893, parce que les
faces contre les chunks voisins ne sortent plus. Son « voisinage » d'avant
ne mesurait que sa propre façon de le bâtir.

Par passe, sur un fil, par la `Grille` de l'application (la sonde de
l'audit) :

| Passe, par section | Terrain avant | Terrain après | Bâti avant | Bâti après |
|---|---:|---:|---:|---:|
| voisinage | 23,9 µs | **8,9** | 23,3 µs | **9,4** |
| carte d'opacité | 9,9 | **2,9 à 4,1** | 5,0 | **3,0 à 4,1** |
| gloutonne | 3,3 | **1,8** | 22,8 | **12,3** |
| modèles | 4,8 | **0,1** | 5,7 | 6,4 |

L'opacité varie d'une compilation à l'autre — la même boucle, inlinée
différemment —, et le banc, qui passe par un objet de trait, la donne à
7,05 µs contre 9,5 à 11,5 avant.

#### Ce qui a été trouvé, et laissé

- **Les images de vol au-delà de 6 ms sont TOUTES des images où un tampon
  GPU grandit.** Le fil principal y travaille 0,3 ms ; c'est `soumettre`
  qui prend de 5 à 14 ms, parce que lavapipe exécute sur le processeur la
  copie GPU → GPU de l'ancien contenu. Sur une vraie carte, cette copie
  tourne sur le GPU. Rien à optimiser ici tant qu'on ne mesure pas sur du
  matériel : `TF_PHASES=1 cargo run --release -p tf-app --example vol --
  --gpu synchro`, puis les phases de chaque image au-delà du budget.
- **Le vol ne voit pas le chargement** : il intègre deux cellules par image
  au plus (`CELLULES_PAR_IMAGE`), et le chargeur en fournit davantage.
- **Le niveau de compression de la copie de travail : tranché, niveau 1.**
  Un choix de place, pas de justesse, que l'utilisateur a fait pour la
  vitesse. Médianes de trois passes alternées des deux binaires
  (`cargo bench -p tf-ops --bench edition -- "edition/0_chaine"`) : la
  chaîne complète **95,2 → 76,2 ms** (− 20 %), la chaîne bordée 95,2 →
  77,3 ms. Les chunks réécrits pèsent 36 % de plus qu'au niveau 2
  (`cargo run --release -p tf-ops --example compression`) — dans la copie
  de travail, et dans la save pour les seuls chunks édités, jusqu'à ce que
  le jeu les réécrive.
- **La fraction d'un passage de dégradé en sphère** — une division et une
  racine sur 128 bits par case, là où le passage couvre l'essentiel du
  volume. Et le champ de bruit, 46 ns par case en Perlin, 246 en cellules
  (`cargo run --release -p tf-ops --example couts_bruit`).

### Les étages

```bash
cargo bench -p tf-ops --bench etages -- "^etages/"
```

Une section Anvil porte une palette et 4 096 indices. Presque toute opération
WorldEdit s'exprime sur la palette seule : le chemin rapide n'est pas « itérer
plus vite », c'est **ne pas itérer**.

Sur une **région pleine** — 24 576 sections, 100 663 296 blocs — médianes
criterion :

| Scénario | Étage atteint | Temps |
|---|---|---:|
| cible ABSENTE de la save | rien — O(palette) | **1,31 ms** |
| `//set` uniforme | section — O(1) | **1,71 ms** |
| `//replace` | **palette** — O(palette) | **1,25 ms** |
| `//replace`, sélection bordée d'un bloc | palette sur 6 324 sections, **complément** sur 1 196 | **7,71 ms** |
| mélange pondéré (dépend de la position) | **bloc** — O(blocs) | 1 034 ms |
| `//replace` en COMPTANT les blocs | palette + parcours | 27,2 ms |
| sphère, par sa formule / par un ensemble de cases | palette sur 2 610, bloc sur 1 026 | 40,8 / 16,2 ms |
| dégradé en plan, linéaire / en sphère, doux | bloc | 1 071 / 2 829 ms |

Ce que le pack par largeur et l'étage complément ont changé — les deux
versions mesurées l'une après l'autre sur la même machine, par la même
commande :

| Scénario | Avant | Après |
|---|---:|---:|
| `//replace`, sélection bordée d'un bloc | 26,0 ms | **7,71 ms** (× 3,4) |
| `//replace` en comptant | 44,6 ms | **27,2 ms** |
| sphère par sa formule / par un ensemble | 47,2 / 23,0 ms | 40,8 / 16,2 ms |
| mélange pondéré | 1 152 ms | 1 034 ms |
| dégradé en plan / en sphère | 1 208 / 2 967 ms | 1 071 / 2 829 ms |
| cible absente, `//set`, `//replace` | 1,30 / 1,54 / 1,20 ms | 1,38 / 1,59 / 1,25 ms |

La dernière ligne est la médiane de trois passes ALTERNÉES des deux binaires
(`--bench "etages/(1_cible|2_set|3_replace_palette)"`) : à ± 6 %, et la
troisième passe à l'avantage du nouveau code, c'est le bruit de la machine —
bien sous le seuil de 25 %. Une seule passe, prise juste après une
compilation, avait annoncé + 55 % sur `//set` : c'est pour ça qu'on alterne.

Le bench **annonce la répartition des étages avant de mesurer** : un chiffre
sans le compte des étages ne prouve pas que le chemin rapide s'est déclenché.

L'étage palette **ne dédoublonne pas**, et c'est ce qui le rend possible : la
longueur de palette ne bouge pas, donc `bits` non plus, donc aucun indice n'est
touché. Dédoublonner faisait retomber 9 216 sections sur 9 216 au chemin lent.

Pour situer : le moteur JS (`we-engine`) fait le même `//replace` par bloc, en
coordonnées monde, en **11 718 ms**.

### La chaîne complète, et où part le temps

```bash
cargo bench -p tf-ops --bench edition
```

`0_chaine_complete` est le VRAI chemin — `appliquer_region` : lecture par le
staging, application, recollement, correctif de journal, écriture dans la copie
de travail. Sur une région pleine :

| | |
|---|---:|
| **chaîne complète** (parallèle, compression de staging niveau 2) | **92,84 ms** |
| la même, sélection décalée d'un bloc sur chaque face (`0_chaine_bordee`) | 95,4 ms — l'alignée, mesurée à côté : 95,3 ms |

Avant l'étage complément, la chaîne bordée prenait 107,0 ms contre 99,6 pour
l'alignée : les sections de bordure se voyaient jusque-là, à travers la
compression.

Les phases sont mesurées **séparément**, et en séquentiel — « sans ça on
optimise au hasard ». Elles ne s'additionnent donc pas à la ligne ci-dessus ;
elles en donnent la FORME :

| Phase, isolée | Temps |
|---|---:|
| `deflate` (niveau 6, séquentiel) | **357,32 ms** |
| `inflate` | 55,52 ms |
| appliquer + encoder les sections | 33,55 ms |
| balayer + décoder | 17,45 ms |
| recoller (`splice`) | **1,71 ms** |

C'est la découpe qui a évité de travailler pour rien : j'allais paralléliser le
CALCUL — les 1,381 ms ci-dessus — alors que la recompression pèse l'essentiel.
Le calcul soigneusement optimisé représentait **0,17 %** de la chaîne d'alors.

Ce qui l'a réglé : paralléliser par CHUNK (× 3,65 sur 4 cœurs, 91 %
d'efficacité), puis choisir le niveau de compression de la copie de travail
plutôt que de le subir — niveau 2 contre 6, deux fois plus rapide pour 11,8 %
de taille en plus. Le niveau 9 coûte **huit fois** le niveau 6 pour 6 % de
gain : jamais. Une copie de travail se réécrit à chaque opération pendant que
l'utilisateur attend ; la sauvegarde finale ne s'écrit qu'une fois.

```bash
cargo run --release -p tf-ops --example empreinte                          # parallèle
cargo run --release -p tf-ops --example empreinte --no-default-features    # séquentiel
```

Les deux rendent le **même octet**. Un résultat qui dépendrait du nombre de
cœurs donnerait deux mondes différents de la même opération, et un journal qui
ne défait pas ce qu'il croit défaire.

### Deux coûts à connaître

| | |
|---|---:|
| Compter les blocs modifiés | **× 21,8** l'opération (1,25 → 27,2 ms) |
| Sélection décalée d'un bloc | **× 6,2** (1,25 → 7,71 ms) : 1 196 sections passent par le complément, aucune par l'étage bloc |

À l'étage palette, compter est exactement le parcours qu'on vient d'éviter : le
comptage exact est donc une OPTION (`Plan::en_comptant`), jamais un service
rendu d'office. Un rapport qui rend `None` est plus honnête qu'un chiffre qui a
coûté vingt fois le travail.

La sélection non alignée — une sélection d'utilisateur ne tombe presque
jamais sur un multiple de 16 — passe par l'**étage complément** quand elle
couvre au moins la moitié de la section : les entrées changent dans la
palette, et seules les cases du DEHORS qui portaient une entrée changée sont
repointées, sur place, vers un doublon qui garde l'ancien état. Une
sélection décalée d'un bloc ne laisse hors d'une section que 256 cases sur
4 096 : on paie celles-là, ni dépack ni repack. Le compte est exact et
gratuit — chaque entrée se compte sur les mots packés, seize cases à la
fois, puis on ôte le dehors. En dessous de la moitié, l'étage bloc coûte
moins que le complément, et c'est lui qui sert.

Ce qui le rend sûr : sa règle est une fonction de la section
(`Section::complement_possible`) que le verdict lit sans rien dépacker et
que l'exécution relit ; elle refuse une section homogène, l'ancien packing à
cheval, un tableau de la mauvaise longueur, une largeur qui n'est pas celle
que le jeu déduirait, et une palette qui n'aurait pas la place des doublons
— comptée en ENTRÉES, parce que `bits_for` plafonne à 12 bits et qu'une
palette pleine de 4 096 entrées ne prend pas d'indice 4 096. Croisé au
chemin lent sur trois mille sections tirées au hasard (palettes de 2 à 100
entrées, cibles dans la palette ou non, sélections qui manquent la section),
la règle croisée à l'exécution à chaque largeur, et relu de bout en bout
dans le fichier écrit.

### Une forme répond par SECTION avant de répondre par case

```bash
cargo run --release -q -p tf-ops --example editer -- /tmp/monde-essai --sel "0,-40,0,63,20,63" --poser minecraft:stone --sphere 20
```

Une sphère, un cylindre, une pyramide ne sont pas des masques : un masque est
un prédicat sur l'ÉTAT, une forme sur la POSITION. Les mélanger ferait
retomber `//replace` à l'étage bloc. Une forme a donc son propre chemin
rapide, sur l'autre axe : là où le masque répond sur la PALETTE, la forme
répond sur la SECTION, et en une seule fois pour ses 4 096 cases.

| Verdict | Ce qu'il évite |
|---|---|
| `Dehors` | la section n'est même pas décodée |
| `Dedans` | l'étage palette reste ouvert — une sphère pleine s'écrit en O(palette) en son cœur |
| `Partielle` | seule la coque paie le parcours par bloc |

Les trois sont EXACTS, et c'est le test qui le dit : il compare le verdict aux
4 096 cases, section par section, sur toutes les formes et une couronne
autour. Un « Dedans » faux écrirait hors de la forme, un « Dehors » faux y
laisserait un trou, et ni l'un ni l'autre ne se voit sur une capture d'écran.

Le volume est croisé avec un compteur INDÉPENDANT : une sphère de rayon 20
écrit **36 137** blocs et sa coque d'épaisseur 2 en écrit **9 392** —
exactement ce qu'un parcours naïf compte, au bloc près.

**Ce que les formes coûtent aux opérations qui n'en ont pas.** Mesuré binaire
contre binaire, alternés, médiane de 3 — pas de `git stash` entre deux
exécutions, les deux binaires sont construits une fois pour toutes :

| | avant | après | |
|---|---:|---:|---|
| `//replace` cible absente | 1,87 ms | 1,95 ms | +4,5 % |
| `//set` uniforme | 1,75 ms | 1,94 ms | +10,6 % |
| mélange, étage bloc | 1 217 ms | **1 190 ms** | **−2,2 %** |

L'étage BLOC — le seul qui compte à grande échelle — est à parité, et ça a
demandé deux corrections : `couverture` en ligne (le cas `Boite` se réduit à
un test de discriminant) et le test de forme passé en paramètre de
COMPILATION (`etage_bloc::<BORDE>`). Un branchement par bloc, même
parfaitement prédit, coûtait 5,9 % sur cent millions de cases.

Les deux premiers sont la répartition d'étage, et **elle pèse 0,17 % d'une
opération réelle** — 1,35 ms sur 800, le reste étant la recompression.
Continuer à les chasser serait le piège n° 1 du dépôt, pour la troisième
fois.

### Les coffres suivent les blocs, et ça ne coûte rien

```bash
cargo run --release -q -p tf-ops --example semer  -- /tmp/monde-essai 1
cargo run --release -q -p tf-ops --example editer -- /tmp/monde-essai --sel "0,-40,0,31,-20,31" --copier-vers "0,0,0" --avec-air
```

Le contenu d'un coffre n'est pas dans la grille de blocs : c'est une liste à
part du chunk, dont chaque entrée porte ses propres coordonnées MONDE. Une
entrée voyage par ses OCTETS et **seules ses trois coordonnées sont réécrites**
— douze octets, à une position que le balayage a relevée. Rien n'est ré-encodé,
donc le contenu du coffre, le texte d'un panneau et les données d'un mod ne
peuvent pas être abîmés : c'est la même propriété structurelle que le splice.

| | |
|---|---:|
| Balayage d'une région pleine, sans le suivi | 6,07 ms |
| Balayage d'une région pleine, avec | **6,04 ms** (médiane de 3, A/B dans la même séance) |

L'écart est sous le bruit, et loin des 25 % qu'il faudrait pour annoncer quoi
que ce soit. Mesuré à `--quick`, le même A/B annonçait **−25 %** : un raccourci
de mesure n'est pas une mesure.

Le contrôle qui compte n'est pas un temps, c'est un NON-changement. Copier un
extrait, le tourner quatre fois — donc l'identité — et le reposer à sa propre
place doit rendre **zéro chunk modifié**, coffres compris :

```text
copié : 32 × 21 × 32 en 2 ms · 21 état(s) distinct(s) · 8 block entities
2 ms · 0 chunks modifiés · étages : rien 8 · section 0 · palette 0 · bloc 0
block entities : 8 posée(s) · 0 retirée(s) (leur bloc a disparu)
portée réelle : rien n'a été écrit
```

Deux règles tiennent ce zéro, et chacune a coûté une faute :

- **une entité posée prend la place EXACTE de celle qu'elle remplace.**
  Ajoutée à la fin, elle réordonnerait la liste : mêmes entrées, autres octets,
  donc un correctif de journal pour rien ;
- **le retrait se déduit de la CASE, jamais de la boîte.** Une entité dont la
  case a changé d'état part avec son bloc ; juger sur les `bornes` de
  l'opération détruirait le coffre qu'un `//replace` n'a pas touché.

### Les entités suivent les builds — cadres, tableaux, bêtes

```bash
cargo run --release -q -p tf-ops --example semer  -- /tmp/monde-essai 1
cargo run --release -q -p tf-ops --example recenser_entites -- /tmp/monde-essai
cargo run --release -q -p tf-ops --example editer -- /tmp/monde-essai --sel "0,-40,0,15,-20,15" --copier-vers "32,0,0" --tourner 90
cargo run --release -q -p tf-ops --example editer -- /tmp/monde-essai --sel "0,-40,0,15,-20,15" --deplacer "32,0,0"
```

Depuis 1.17 les entités vivent dans `entities/`, un dossier que rien ne relie
aux blocs. Même principe que les coffres : une entité voyage par ses OCTETS,
et seuls les champs qui la SITUENT sont réécrits, à taille fixe et en place —
`Pos`, `Rotation`, `Motion`, `UUID`, la case et la face d'un cadre ou d'un
tableau, la rotation de l'objet d'un cadre, et les cases dont elle se
SOUVIENT (lit, ruche, laisse nouée, poste de travail). Une table nommée, pas
une heuristique : un `{X, Y, Z}` qu'on ne nomme pas n'est pas une position.

```text
extrait : 16 × 21 × 16 · 2 block entities · 5 entité(s)
entités : 5 posée(s) · 5 retirée(s) de leur ancienne place           ← //move
```

Quatre règles, chacune pour une perte qu'on paierait sinon :

- **une copie reçoit de NOUVEAUX `UUID`**, un déplacement garde les siens.
  Le jeu jette au chargement une entité dont l'`UUID` existe déjà : une copie
  à l'identique ferait disparaître l'original OU la copie, au hasard du
  chargement ;
- **le nouvel `UUID` se hache sur l'ancien et la position d'arrivée** : deux
  collages au même endroit rendent les mêmes entités, que la pose REMPLACE —
  zéro correctif au second ;
- **une entité accrochée suit le bloc qui la PORTE.** Un cadre sur la face
  extérieure d'un mur occupe une case hors du bâtiment ;
- **une entité qu'on ne peut pas poser reste où elle est** — pas de terrain à
  l'arrivée, ou un chunk écrit par une autre version du jeu — et le compte
  rendu le dit. Un chunk d'entités qui n'existait pas naît de ce qu'on y pose,
  et l'annuler le fait DISPARAÎTRE, pas une coquille vide.

Chemin faisant, **le rejeu d'une entrée de journal ignorait les charges
déportées** — le seul chemin d'écriture du dépôt à le faire. Annuler une
opération sur un chunk de plus d'un mégaoctet (une ferme à objets suffit dans
`entities/`) échouait sur une empreinte fausse, et refaire une opération qui
y faisait repasser un chunk n'écrivait pas son `.mcc` : un talon qui désigne un
fichier absent, donc le chunk perdu. Corrigé et tenu par un test.

**Et un `//move` vers du terrain jamais généré perdait le build.** Mis au
jour par ce travail, préexistant : la première passe efface la source, et un
collage n'engendre pas de chunk — mesuré sur le monde d'essai, « 2 coffres
retirés, 0 posé », et les entités laissées flottant à l'ancienne place. Le
déplacement décide maintenant AVANT d'effacer, sur l'extrait déjà en mémoire,
quels chunks d'arrivée recevraient autre chose que de l'air, et refuse
l'opération entière si l'un manque :

```text
opération refusée : le déplacement arriverait dans 1 chunk(s) jamais générés
(dont le chunk 250, 0 — blocs 4000, 0) : un collage n'engendre pas de terrain,
et la source aurait été effacée pour rien. Rien n'a été écrit. […]
```

Ce que le moteur ne sait pas porter exactement est **nommé** : la pose d'un
porte-armure sous miroir, un tableau de mod dont la largeur est inconnue, une
orientation d'un type qu'on ne sait pas lire. `recenser_entites` compte ces
cas sur une vraie save en faisant passer chaque entité par le code même des
opérations.

35 mutations : 34 tuées, et la 35ᵉ a survécu parce qu'elle avait raison —
normaliser `−0,0` ne servait à rien, quatre quarts de tour y ramènent seuls.
La ligne est partie, et le commentaire qui la justifiait était faux. Une autre
n'était tuée que par un test voisin : celui du déplacement indexait les
entités par `UUID`, et une table indexée par la clé qui devrait être unique
AVALE le doublon qu'on cherche — un original oublié derrière sa copie. Il
compte maintenant les vues. Trois mutations recréent enfin les défauts
préexistants du rejeu (ci-dessous) : toutes trois meurent.

### Une séance survit à la fermeture — et n'écrit jamais par-dessus le jeu

```bash
cargo run --release -p tf-app -- <assets> --monde D:\monde     # une séance, reprise si elle existe
cargo test -p tf-world --test session --test staging
cargo test -p tf-app --test seance --test moteur
```

Fermer titiforge sans avoir écrit perdait tout : la copie de travail vivait
dans un dossier temporaire effacé en partant, l'annulation en mémoire. Une
**séance** range les deux à un endroit STABLE, dérivé du chemin canonique de
la save — `%LOCALAPPDATA%\titiforge\seances\<nom>-<empreinte>` sous Windows,
`TITIFORGE_SEANCES` pour le changer. Rouvrir le même monde reprend la copie et
la pile d'annulation ; fermer une séance que la save porte tout entière
l'efface.

```text
séance reprise : 1 région(s) modifiée(s) pas encore écrites dans la save, 3 action(s) dans l'historique
```

**Ce qui la rend sûre, c'est une table de vérité à trois empreintes** par
région recouverte : la BASE (la save quand la copie s'en est écartée), la save
d'aujourd'hui, la copie. À jour, en attente, périmée, ou **en conflit** — la
save a changé ET la copie y porte du travail. Écrire est alors REFUSÉ, avant
même la sauvegarde ; à la reprise, la séance entière est mise de côté, intacte,
dans un dossier voisin, et l'on repart de la save. « À jour » se juge au
CONTENU décompressé et pas aux octets du fichier : une annulation rend un
chunk identique mais recompressé, et jugée aux octets, une séance « éditer
puis tout annuler » survivait pour toujours.

**Ce travail a trouvé une perte de données préexistante, dans le cas le plus
courant.** L'écriture recopiait TOUTES les régions que la copie avait un jour
touchées. Écrire, aller voir en jeu, revenir éditer ailleurs, écrire encore :
la seconde écriture remettait les régions de la première telles qu'avant la
partie — ce que le jeu y avait changé était effacé, sans un mot. L'écriture
n'écrit maintenant que ce qui ATTEND, et une région que la save porte telle
quelle QUITTE la copie : le va-et-vient avec le jeu ne produit plus aucun
conflit, parce qu'il n'y a plus rien à confronter.

Quatre défauts de plus, préexistants eux aussi, et chacun tenu par un test :

- **une annulation qui divergeait dans sa deuxième région avait déjà défait
  la première** — une entrée à moitié annulée que rien ne savait plus
  rejouer. Tout se calcule en mémoire d'abord ; rien ne s'écrit tant qu'un
  correctif diverge, dans n'importe quelle région ;
- **une annulation refusée avançait quand même le curseur** : l'entrée,
  toujours appliquée, passait pour défaite, et « refaire » la réappliquait
  par-dessus elle-même ;
- **une couche qui n'avait écrit que des entités était invisible à la
  reprise** : une source sur disque découvre une dimension par son dossier
  `region/` ;
- **les pierres tombales ne survivaient pas à une reprise** — documenté comme
  un choix tant que rien ne survivait ; devenu un défaut le jour où tout le
  reste survit.

Et un de plus, trouvé par le test qui le visait : **un enregistrement tronqué
au bout du journal** (un arrêt brutal pendant l'écriture) arrête la lecture —
donc tout ce qu'on AJOUTAIT derrière lui ne se relisait jamais. Il est coupé
à la reprise, avant d'ajouter.

Deux fenêtres sur le même monde s'écriraient l'une par-dessus l'autre : le
verrou du système (`File::try_lock`) refuse la seconde, et part avec le
processus. C'est lui qui fait passer la version minimale de Rust à **1.89**.

41 mutations, 41 tuées — dont une au second tour. Elle rendait à la save
une région écrite dans un puits qui n'EST PAS la save : aucun test ne
vérifiait qu'une écriture qui n'atteint pas la save laisse le travail dans la
copie. Et deux tests écrits pour cette série sont d'abord tombés sur leur
PRÉMISSE : les charges déportées de la fixture étaient ORPHELINES — aucun
chunk n'y renvoyait — donc hors du contenu de la région, et le jugement au
contenu avait raison de les ignorer. Ils portent maintenant une vraie région
dont un chunk est déporté.

### Ouvrir un monde sans ligne de commande

```bash
cargo run --release -p tf-app                                   # un double clic suffit
cargo run --release -p tf-app -- <assets> --capture accueil.png --accueil
```

`titiforge` s'ouvre maintenant sans argument. Les assets viennent de
l'installation de Minecraft trouvée sur la machine — par son dossier
`versions/`, jamais par son nom, et seulement si une version y est vraiment
téléchargée — et la fenêtre s'ouvre sur l'**accueil** : les saves de chaque
installation sous le nom que le JEU leur donne (`level.dat`), de la plus
récemment jouée à la plus ancienne ; les mondes récents ; un chemin à coller ;
ou un dossier à glisser sur la fenêtre. Une save dont la séance porte du
travail pas encore écrit est signalée dans la liste — c'est ce qui évite de
croire l'avoir perdu, ou de jouer dans un monde en croyant qu'il porte déjà
les modifications.

**Un monde s'ouvre là où l'on joue**, pas au bloc (0, 0) : `level.dat` donne
la position du joueur — ou le point d'apparition quand il est dans une autre
dimension — et ce sont les 3 × 3 chunks autour qui se chargent d'abord ; le
reste arrive en volant.

**Changer de monde se fait dans la même fenêtre**, et dans un ordre qui rend
l'échec sans dommage : la séance du monde neuf s'ouvre d'abord (sinon rien ne
bouge), sa scène se charge avant que l'ancienne ne parte, et seulement alors
l'ancien moteur s'arrête — ce qui ferme SA séance après sa dernière action.
Un monde d'une autre installation prend les textures de la sienne, sauf si
l'utilisateur a désigné des assets.

Deux défauts trouvés en l'essayant pour de vrai, sous Xvfb : une variable
d'environnement VIDE (`XDG_DATA_HOME=`) était prise pour un chemin, et
rangeait les séances dans un chemin relatif ; et un launcher dont aucune
version n'est téléchargée était choisi comme source d'assets — l'ouverture
échouait, en laissant derrière elle un dossier de séance vide.

23 mutations, 23 tuées — deux au second tour. L'une rendait à une
installation une save rangée hors de `saves/` (une copie de secours) : le
test ne regardait que des chemins qui n'étaient dans AUCUNE installation.
L'autre retirait la borne des récents à l'écriture : la lecture plafonne à
dix, ce qui cachait un fichier d'une ligne de trop — et le dernier geste du
test, re-noter un monde déjà présent, le ramenait justement à dix. Le compte
se vérifie maintenant juste après la boucle.

### Une rotation dans la coque tourne aussi les états

La coque passait `regle: None` au moteur. Un « Copier vers » tourné d'un
quart de tour DANS LA FENÊTRE déplaçait donc les cases et laissait chaque
escalier, chaque porte, chaque échelle dans son orientation d'origine — sans
un mot, alors que la ligne de commande, elle, le disait. C'est le build « à
moitié tourné » que `presse.rs` interdit de taire, et il est passé parce que
le moteur et la ligne de commande étaient testés, pas la jonction de la coque.

Les règles se dérivent du pack dans un fil à elles dès l'ouverture — 629 ms sur
le codex du serveur (`cargo run --release -p tf-blocks --example deriver`),
qu'aucune image ne paie — et le moteur ne les ATTEND que la première fois
qu'une opération lui demande de tourner un état. Un monde d'une autre
installation apporte d'autres assets, donc d'autres règles, sans relancer le
moteur. La réponse dit maintenant les deux cas : aucune règle, ou des états que
le pack ne sait pas tourner (les `multipart` — murs, clôtures, vitres — n'ont
pas de règles dérivées, voir § 5).

7 mutations : 6 tuées, 1 équivalente — un défaut « en attente » ne peut pas
bloquer, puisqu'une livraison abandonnée vaut « aucune règle ». **La première
exécution a PENDU** : la mutation qui laisse une livraison lâchée muette
faisait attendre le moteur pour toujours, et le test ne rougissait pas — il
pendait dans le `Drop` du moteur, qui joint son fil. Chaque scénario tourne
maintenant dans un fil témoin à attente bornée, et la même faute sort en une
phrase.

### Le document des composants vit dans le monde

La couture des composants, posée avant eux. Un composant a besoin d'un
DOCUMENT — ses définitions, ses instances — et ce document a les mêmes
exigences qu'une région : ne jamais toucher la save avant l'écriture, y partir
après la sauvegarde, survivre à la fermeture, et s'annuler par le même Ctrl+Z
que les blocs qu'il a fait poser.

Il est donc un **fichier du monde qui n'est pas une région** :
`titiforge-<nom>` à la racine de la save, comme la métadonnée de la copie de
travail. La copie d'abord, la save sinon (`Staging::lire_fichier`) ; écrit dans
la copie seulement (`ecrire_fichier`) ; emporté dans la save par l'écriture,
APRÈS la sauvegarde et jamais sur un refus ; compté comme du travail par la
séance, qui ne s'efface pas s'il attend. Dans la save, il voyage avec le
monde qu'on s'échange.

Le journal a un genre de correction de plus, `Correction::Fichier` : la plage
qui change, resserrée, dans les deux sens, gardée par l'empreinte du fichier
entier. Il s'écrit **enveloppé** — son code, puis un seul blob — parce que
c'est la seule forme qu'une version antérieure lit comme `Inconnu` et garde
telle quelle ; écrit à plat, il ferait lire de travers tout ce qui le suit.

**Un défaut ancien trouvé en l'écrivant** : `rejouer` sautait en silence toute
correction qui n'était pas un chunk. Une entrée écrite par une version plus
récente — ou par un greffon absent — était donc défaite À MOITIÉ, sans un mot,
alors que le journal promet l'inverse depuis le début. Elle est maintenant
refusée entière, avant toute écriture.

19 mutations, 19 tuées. Une ligne est partie en chemin : la séance allégeait
les fichiers identiques à la reprise, ce qui n'achetait rien d'observable —
la fermeture et l'écriture le font, et « en attente » se juge au contenu.

### Choisir un bloc sans connaître son identifiant

```bash
cargo run --release -p tf-app -- <assets> --capture bloc.png --bloc "oak st"
```

Chaque champ de bloc — ceux des opérations, chaque entrée d'un mélange, et le
bloc EN MAIN que posent « Poser » et le pousser-tirer — propose sous le texte,
dans cet ordre : le bloc **visé** sous le curseur, les **récents**, ce que le
**monde** porte déjà sous l'état exact que le jeu a écrit, puis ce que le
**pack** déclare. On tape `oak st`, on voit les escaliers et les tabourets de
chêne, vanilla et `minefield:*` mêlés ; Entrée prend le premier, un clic en
prend un autre. La **pipette** (bouton, ou Alt + clic gauche dans les deux
modes) met le bloc visé en main. Les récents se gardent d'un lancement à
l'autre, à côté des séances (`blocs.txt`).

**Le défaut trouvé en l'écrivant était dans le moteur, pas dans l'interface.**
Un bloc tapé était interné TEL QUEL : `minecraft:oak_stairs[facing=east]` —
la syntaxe du jeu et de WorldEdit, celle que tout le monde tape — devenait un
nom de bloc crochets compris, que l'écriture recopiait dans la save. Le
normaliseur ramène maintenant tout paramètre de bloc à la clé canonique
(`cle_de_bloc`) : minuscules, `minecraft:` par défaut, propriétés triées, et
un texte illisible REFUSÉ en nommant l'opération et le paramètre. Un bloc
lisible mais inconnu du pack et du monde se signale sous le champ — c'est
presque toujours une faute de frappe, et le jeu remplace ce qu'il ne connaît
pas par de l'air.

Un second, dans la coque, que le sélecteur aurait rendu quotidien : les
touches tapées dans un champ de texte pilotaient AUSSI la caméra — chercher
« dirt » la faisait filer à droite — et **Échap dans un champ quittait
l'application**. Les appuis sont ignorés tant qu'egui tient le clavier ; les
relâchements passent toujours, sinon une touche de vol enfoncée avant le focus
resterait tenue.

23 mutations : 22 tuées, dont deux au second tour, et une ÉQUIVALENTE —
sauter le premier mot d'un nom dans le test « début de mot » ne changeait
rien, puisque ce mot est déjà couvert par le préfixe : la ligne a été retirée
plutôt que défendue. Des deux tuées au second tour, l'une retirait le
dédoublonnage des récents relus d'un fichier — `stone` et `minecraft:stone`
sont le même bloc, et le test ne le disait pas. L'autre tient à une règle
changée en cours de route, sur ce que la CAPTURE montrait : une recherche de
plusieurs mots prenait le rang de son pire mot, ce qui mettait
`dark_oak_stool` à égalité avec `oak_stool` pour « oak st ». C'est
maintenant la somme — et le premier test écrit pour la fixer passait avec
l'ancienne règle, la longueur départageant déjà dans le bon sens. Il choisit
maintenant des noms dont la longueur tire dans le MAUVAIS sens. Les deux
mutations du chemin d'Entrée, elles, pilotent egui sans fenêtre : sans ça, le
test n'aurait vérifié que la liste, pas ce qu'Entrée en fait.

Relu avant de commiter : le sélecteur suivait la table d'états de la scène en
devinant qu'elle avait changé quand elle RACCOURCISSAIT. Or un rechargement en
refait une, et une table rechargée plus longue que l'ancienne en aurait fait
sauter le début — en gardant les blocs de l'autre. C'est le piège du `StateId`
relatif à SON interner, une fois de plus : la table se désigne par son NUMÉRO
(`Ouvert::rechargements`), jamais par sa longueur.

### On remaille des ZONES, pas leur union

```bash
cargo test -p tf-app --test chantier lointain
```

Une réponse du moteur portait l'UNION de ce que l'opération avait écrit, et
la coque remaillait cette boîte. Pour trois blocs posés, c'est exact ; pour
les deux bouts d'un `//move`, c'est tout ce qui est ENTRE eux : un build de
5 × 3 × 5 déplacé de deux cents blocs en diagonale refaisait **196
sections**, et décompressait les 225 chunks de la boîte pour en garder onze.
Le compte grandit comme le carré de la distance — le rechargement de zone
que ce dépôt s'interdit depuis `ExeWorldEdit`, entré par la porte des bornes.
Un `//stack`, deux éditions arrivées dans la même image, ou une mise à jour
de composant sur des instances éparpillées faisaient la même chose.

Les réponses portent maintenant des **zones**, une par chunk de blocs écrit
dans la dimension regardée (`moteur::zones_de`), tirées des CORRECTIFS : une
entrée de journal les porte aussi, donc annuler et refaire les ont sans rien
stocker de plus. La scène les remaille une à une avec leur marge
(`Ouvert::remailler_zones`) et les relit par région, en ne décompressant que
les chunks visés (`sections_de_si`). Même déplacement : **11 sections, 11
chunks** — un compte qui ne dépend plus de la distance, puisque seuls les
chunks ÉCRITS donnent une zone.

| `//move` de (200, 0, 200), build de 5 × 3 × 5 | avant | après |
|---|---:|---:|
| sections remaillées | 196 | 11 |
| chunks décompressés pour les relire | 225 | 11 |

Deux compteurs et pas un chronomètre (`sections_remaillees`,
`chunks_relus`) : le second est né de la batterie de mutations — relire la
boîte ENTIÈRE et n'en garder que les deux bouts donne exactement la même
scène, et rien d'autre ne le voyait. 16 mutations : 15 tuées, dont quatre au
second tour (le test des zones plaçait les chunks de points d'intérêt, d'entités
et du Nether HORS des bornes, qui les écartaient avant les filtres qu'il
prétendait vérifier), et une ÉQUIVALENTE ici — le filtre des sections
présentes dans la relecture, gardé parce qu'une colonne peut être relue sur
une hauteur que le remaillage ne refait pas.

### Le bord de la carte : ce que le jeu n'a pas (fini de) générer

```bash
cargo test -p tf-anvil --test statut
cargo test -p tf-world --test lecture
cargo test -p tf-ops --test edition --test deplacer --test mobiles
cargo test -p tf-app --test moteur
```

Deuxième retour de l'essai sous Windows, sur un monde neuf : un « Remplir »
de 3 719 352 blocs en a écrit 1 220 856 et s'est arrêté net au bord du
terrain. Ce n'était pas l'affichage : une opération n'engendre pas de chunk
— on ne sait pas générer le terrain, et un chunk vide posé là serait un trou
dans le monde —, donc elle saute ceux que le jeu n'a jamais générés. Elle le
faisait EN SILENCE ; elle le dit maintenant (« N chunk(s) de la zone jamais
générés par le jeu : rien n'y est écrit »), dans la fenêtre comme dans
`editer`. Le compte se déduit de ce qui existe, donc il reste exact sur une
sélection démesurée dont on ne visite que les régions présentes.

**Un chunk à MI-génération n'est pas un chunk.** Au bord de toute zone
explorée, le jeu laisse une couronne de chunks à une étape intermédiaire
(`Status` = `noise`, `liquid_carvers`, `features`…) et reprend leur
génération quand un joueur approche : le bruit remplit ce qui est solide, la
surface change en herbe la pierre qui voit le ciel, les grottes creusent,
minerais et arbres se posent. On les affichait et on y écrivait comme dans
les autres — un mur posé là serait ressorti en jeu couvert d'herbe et semé
de minerai. Ils ne sont plus ni affichés, ni écrits, ni copiés ; la garde du
`//move` et les entités d'un collage les comptent absents, par UNE règle
(`chunk_genere`). La liste (`STATUTS_INCOMPLETS`) ne nomme que ce qu'on SAIT
incomplet : un statut inconnu reste traité comme fini, parce que le deviner
incomplet cacherait le monde de quelqu'un. Conséquence visible : le bord de
la carte affichée recule d'un ou deux chunks, là où le jeu, lui, ne montrait
déjà rien.

**Et « illisible » dit pourquoi.** Le chargeur annonçait « la région
r.-1.-2.mca porte 1 chunk(s) illisible(s) » sans rien de plus. Le bilan de
lecture porte maintenant, pour les premiers, le chunk et la cause — `.mcc`
introuvable, compression inconnue, en-tête qui pointe hors du fichier (un
`.mca` copié pendant que le jeu l'écrivait), NBT abîmé. En chemin : la
lecture d'AFFICHAGE n'allait jamais chercher la charge d'un chunk déporté en
`.mcc` — un chunk de plus d'un mégaoctet compressé s'affichait « illisible »
pendant que les opérations le lisaient très bien.

**22 mutations, toutes tuées** : 12 sur le compte des chunks absents et les
raisons des illisibles, 10 sur les chunks à mi-génération — le statut lu aux
deux dispositions, la liste qui ne devine pas, et chacun des cinq endroits qui
le lisent.

### Une opération qui échoue en route ne laisse rien

```bash
cargo test -p tf-ops --test tout_ou_rien
```

Une opération écrit au fil de l'eau : une région après l'autre, la source
d'un `//move` avant sa destination, les blocs avant les points d'intérêt et
les entités. Qu'une écriture refuse — disque plein, droits, fichier tenu — et
ce qui était déjà écrit RESTAIT dans la copie de travail, sans entrée de
journal : hors de portée de tout Ctrl+Z, et de quoi faire DIVERGER
l'annulation des actions précédentes sur les mêmes chunks. Pour un `//move`,
c'était un build effacé dont la copie n'arrivait jamais — le cas même que le
refus du terrain absent devait empêcher, arrivé par un autre chemin.

`appliquer`, `coller`, `deplacer` et `empiler` défont maintenant leur rapport
partiel avant que l'erreur ne remonte (`echouer`, qui passe par
`defaire_rapport`, donc par le chemin du Ctrl+Z et ses empreintes) ; toute
l'exécution du catalogue passe par eux. Si même défaire échoue, l'erreur le
dit (`Erreur::AMoitie`). Trouvé en écrivant les composants, dont une mise à
jour écrit sous vingt instances.

La panne est PROVOQUÉE — `MemorySource::tomber_en_panne`, par région, par
dossier, par budget d'écritures ou sur un fichier du monde — et chaque test
vérifie que l'échec vient bien de la passe visée : sans ça, un test des
entités passait aussi bien si la panne frappait les blocs. 11 mutations,
11 tuées.

Reste ce qu'aucun rapport ne décrit : un ARRÊT du programme en pleine
écriture (voir § 7, `fsync`).

### Les composants : une définition, vingt instances, un seul Ctrl+Z

```bash
cargo test -p tf-ops --test composant
```

La sortie de la phase 7, écrite comme un test : une fenêtre posée vingt fois
dans les six orientations, son prototype retouché, et la mise à jour qui suit
PARTOUT — chaque instance vérifiée case par case contre une orientation
écrite à la main — puis UN Ctrl+Z qui rend l'ancienne définition dans les
dix-neuf instances ET dans le document, sans défaire les vingt poses.

Le moteur est dans `tf-ops/src/composant.rs` ; le document vit dans le monde
(`titiforge-projet`, voir plus haut), s'annule avec les blocs, et
`composant::faire` est la seule porte : lire le document, faire l'action,
en faire UNE entrée de journal. Trois étapes laissées à l'appelant auraient
été trois occasions d'oublier la dernière.

**Une mise à jour n'écrit que ce qui CHANGE entre l'ancienne définition et la
nouvelle** — un bloc, ou les octets d'un coffre. La première version
réestampait toute la matière de la nouvelle définition, ce qui avait l'air
équivalent et ne l'était pas : un coffre qu'un joueur a rempli dans l'une des
vingt maisons était REMIS au contenu de la définition, dans les vingt, à
chaque retouche de n'importe quel bloc. Une retouche faite dans une instance
survit maintenant là où la définition ne change pas ; elle cède là où elle
change. Et ce qui s'écrit est ROGNÉ : changer le sommet d'un mât de quarante
blocs visite une section sous chaque instance, pas trois — compté, pas
chronométré (`etages` du rapport).

Quatre défauts trouvés en relisant le module avant de le livrer, chacun avec
son test :

- **Une maison intacte se croyait changée.** Les octets d'une block entity
  portent les coordonnées MONDE d'où on l'a prise, et l'ordre du ramassage
  suit le découpage en chunks. Deux copies du même coffre prises à deux
  endroits différaient donc, et mettre à jour depuis une instance qu'on
  n'avait pas touchée réécrivait les vingt. Le contenu est maintenant
  canonique : coordonnées locales, entités triées, variantes de l'air
  ramenées à l'air.
- **Une définition trop grande pour être relue.** La copie accepte cinq cents
  millions de cases, le décodeur seize : créer un composant plus grand
  écrivait un document que la lecture suivante refusait — tous les
  composants du monde devenaient inaccessibles. Refusé à la création, avant
  même de copier.
- **Le Nether restait à l'ancienne définition.** La mise à jour ne
  réestampait que la dimension de l'instance modifiée ; les autres, laissées
  périmées, auraient fait calculer la mise à jour suivante contre une
  définition qu'elles n'avaient jamais portée. Toutes les dimensions suivent
  maintenant, et le compte rendu dit combien étaient ailleurs.
- **Une action qui échoue en route laissait ses premières écritures.** Vingt
  instances s'écrivent l'une après l'autre : qu'une région refuse à la
  douzième, et les onze premières restaient dans la copie de travail sans
  entrée de journal — aucun Ctrl+Z ne les atteignait, et celui de leur pose
  DIVERGEAIT. Le rapport partiel est maintenant rejoué à l'envers
  (`edition::defaire_rapport`), par le chemin du Ctrl+Z, donc avec ses
  empreintes ; le terrain manquant se vérifie sous TOUTES les instances avant
  la première écriture ; et si défaire échoue aussi, l'erreur le dit. Le
  test fait échouer l'écriture à l'endroit voulu avec une copie de travail
  « capricieuse ».

**Dans la coque**, l'outil « Composant » de la Conception : la fiche de
l'inspecteur liste les définitions du monde, crée depuis la sélection,
renomme, choisit l'orientation de la pose ; le clic gauche pose la définition
choisie à la case visée, le droit la tourne d'un quart de tour ; l'instance
sous le curseur se met à jour ou se détache d'un bouton. Les instances ont
leur CONTOUR dans la vue — plus vif pour celles de la définition choisie,
blanc pour celle qu'on vise —, parce que leurs blocs ne sont que des blocs.

```bash
cargo run --release -p tf-app -- <assets> --monde <save> --outil composant --capture composants.png
```

Le document ne se décode pas dans l'interface : le fil le PUBLIE (un `Arc`
et une version) au lancement et après chaque action, annulation et
rétablissement compris, et la coque ne recopie que ce qui a changé. Le
document entier plutôt qu'un résumé : un résumé aurait eu sa propre règle
pour « l'instance sous le curseur », et deux règles pour la même chose
finissent par diverger. 15 mutations sur ce chemin, toutes tuées (trois au
second tour) — et une vérification retirée en route, parce qu'elle doublait
exactement le refus d'un document illisible que `faire` porte déjà.

65 mutations, toutes tuées — trois au second tour, et chacune pour une
raison qui valait d'être sue. L'une acceptait un indice de case ÉGAL à la
longueur de la palette : le test forgeait un 99, jamais le cas limite.
L'autre retirait l'inversion de l'ordre quand on défait un rapport : le test
« deux instances dans le même chunk » les posait en x = 30 et x = 32 — deux
chunks différents, donc rien à inverser. La dernière ne comptait plus les
états que le retour dans le repère de la définition ne sait pas détourner :
les autres instances tournées les comptaient à sa place. Elle a aussi montré
que le compte ADDITIONNAIT le même état vu dans trois orientations ; ce sont
maintenant des états distincts.

### Les formats d'échange : ce que les outils écrivent, pas ce qu'ils disent

```bash
cargo test -p tf-formats
cargo run --release -p tf-formats --example formats
cargo run --release -p tf-formats --example lire -- <fichier>
```

`tf-formats` lit et écrit `.schem` (Sponge v1 à v3 — v1 en lecture),
`.litematic` (v4 à v7) et le `.nbt` des blocs de structure, entre un fichier et
le presse-papiers du moteur. Chaque lecteur et chaque écrivain suit le CODE
de l'outil d'origine (`SpongeSchematicV2Writer`, `LitematicaSchematic`,
`StructureTemplate`), pas seulement la spécification — et c'est là qu'est la
moitié du travail :

- **WorldEdit et Litematica ne lisent pas le même `.schem` v2 de la même
  façon.** WorldEdit y écrit la position des entités dans le repère du monde
  copié ; Litematica, qui l'ouvre aussi, la prend relative au coin. On écrit
  donc le coin à l'ORIGINE : les deux lectures coïncident, et l'ancre voyage
  dans `WEOffset`. À la lecture, un v2 aux entités relatives se reconnaît à ce
  qu'elles tombent dans la boîte sans décalage.
- **Litematica 1.18 n'ouvre pas le `.schem` v3** : pour le serveur, c'est le
  v2 qui voyage partout.
- **Litematica laisse `TileX/Y/Z` dans le repère du monde d'origine** — la
  position d'un cadre est réécrite, sa case d'accroche non, et c'est elle qui
  décide où le jeu le repose. La case se RETROUVE depuis la position par la
  formule du jeu prise à l'envers ; la parité d'un tableau s'y lit au
  demi-bloc près, sans table de motifs. Une entité accrochée de mod, elle, se
  traduit quand le repère est connu, et se NOMME sinon.
- **Rien n'est ré-encodé** : un coffre, un porte-armure, une donnée de mod
  voyagent par leurs octets ; seuls les champs qui les situent sont écrits.
  Un `minefield:*` reste un `minefield:*`.
- **Un fichier ne fait jamais allouer plus que ce qu'il contient** : les
  données Sponge doivent porter un varint par case AVANT qu'on réserve la
  grille ; deux régions Litematica minuscules à vingt mille blocs l'une de
  l'autre sont refusées ; une structure est plafonnée ; une bombe gzip
  s'arrête au plafond.

Mesuré (`-p tf-formats --example formats`), un extrait de 256 × 192 × 256 = 12,6 millions de
cases, 768 coffres, médiane de trois :

| format | écrire | lire | taille |
|---|---:|---:|---:|
| `.litematic` | 213 ms | 104 ms | 1,34 Mo |
| `.schem` v2 | 298 ms | 85 ms | 0,97 Mo |
| `.schem` v3 | 282 ms | 80 ms | 0,97 Mo |
| `.nbt` de structure | 6 945 ms | 4 877 ms | 32,6 Mo |

Le `.nbt` est une LISTE de blocs — une trentaine d'octets par case, air
compris — d'où son plafond à 128³ cases, dans les deux sens : un bloc de
structure n'en sauve de toute façon pas plus de 48³.

**61 mutations, toutes tuées** — trois au second tour : une entité accrochée
de mod dans un repère connu, et les octets en trop après une entité ou une
block entity faite de ses seuls octets. Dresser la liste des mutations AVANT
de les lancer avait déjà montré dix cas qu'aucun test ne prenait : un passager
dans le repère du monde, une entité sans `Pos`, un `.schem` v1, une block
entity dans une région Litematica qui ne commence pas à l'origine, la
frontière exacte de la v7 (1.20.5), des indices trop courts, une entité sans
`id`, des block entities hors de la boîte ou en double, un champ en double.

### Échanger dans la coque : un fichier, le presse-papiers, et « Coller »

```bash
cargo test -p tf-app --test moteur --test etat --test interface
cargo run --release -p tf-app -- ../titisite/public/codex --capture coller.png --importer porte.litematic
```

Le panneau ÉCHANGES, sous la sélection, et l'outil « Coller » en mode
Conception :

- **Exporter la sélection** l'écrit là où l'outil qui la lira la CHERCHE :
  `schematics/` de l'installation pour Litematica,
  `config/worldedit/schematics/` pour WorldEdit en solo, et
  `generated/minecraft/structures/` DU MONDE pour un bloc de structure, qui y
  charge `minecraft:<nom>`. Le fichier emporte le `DataVersion` du monde, lu
  dans `level.dat` — 1.18.2 à défaut. Le dossier reste modifiable, et le
  chemin se lit avant le clic.
- **Un export n'écrase JAMAIS.** Le nom se RÉSERVE (`create_new`, atomique),
  les octets vont dans un temporaire, puis le temporaire remplace la
  réservation : exporter deux fois « porte » donne `porte.litematic` et
  `porte (2).litematic`, et un arrêt en plein milieu laisse au pire un fichier
  vide sous le nom voulu — jamais un fichier tronqué qui se lirait à moitié.
  Le nom passe par `nom_de_fichier`, qui ne retire que ce que Windows refuse
  VRAIMENT : « Vallée » et « 한국어 건물 » sortent tels quels.
- **Importer** : la liste montre les fichiers des trois dossiers, du plus
  récent au plus ancien ; un chemin se colle, un fichier se GLISSE sur la
  fenêtre. C'est le CONTENU qui décide du format — la liste ne regarde une
  extension que pour se remplir. Le fichier lu devient le presse-papiers, et
  l'outil « Coller » passe en main.
- **Le presse-papiers vit dans le fil moteur**, avec les états et leur
  interner, et le fil en PUBLIE un résumé — taille, source, version, remarques
  de lecture — comme le document des composants : l'interface ne décode rien.
  Un fichier d'un Minecraft plus récent que le monde se dit en rouge.
- **« Coller »** pose le coin de plus petites coordonnées sur la case de
  pose, accrochage compris, dans l'orientation choisie : le clic droit tourne
  d'un quart de tour, et les états tournent par les règles dérivées du pack.
  Un CONTOUR ambre montre la boîte d'arrivée avant le clic — pour le
  composant choisi aussi. Sans « coller aussi l'air », ce qui est là reste :
  on pose un bâtiment sur un terrain ; avec, l'air de l'extrait creuse. Un
  Ctrl+Z défait le collage entier, et c'est la seule des quatre commandes qui
  entre dans la séance : exporter, importer et copier n'écrivent rien dans le
  monde.

**24 mutations, toutes tuées.** Trois ont survécu au premier tour, chacune
faute d'un test : un nom de quatre lettres qui commence comme un port sans en
être un (`COMX`), un presse-papiers VIDE publié qui mettait quand même l'outil
en main, et « coller aussi l'air » qui n'arrivait pas jusqu'au moteur. Sept
visent ce qu'une relecture a ajouté ensuite : Windows réserve aussi les ports
en exposant (`COM¹` à `LPT³`) et `CONIN$`, et juge `CON .txt` comme `CON` ; le
`.schematic` d'avant 1.13 reste dans la liste, pour que la lecture le NOMME au
lieu que la liste le taise ; et le dossier d'export tapé s'y ajoute — une
fois, même quand c'est un dossier par défaut.

### Viser sous la souris, pas au centre de l'écran

```bash
cargo test -p tf-app --test etat
cargo test -p tf-render --test viser
cargo run --release -p tf-app -- <assets> --monde <save> --capture vise.png --curseur 640,640
```

Le premier retour de l'essai sous Windows, avant tout le reste : « la
sélection se fait au centre de la caméra et non sur le curseur ». La coque
avait repris la visée du jeu — le bloc au milieu de l'écran, un « + » pour le
montrer — alors qu'ici la caméra tourne à la molette enfoncée : la souris ne
pilote pas le regard, elle MONTRE. Tout part maintenant du pixel sous la
souris : les deux coins de l'Édition, poser, casser, la pipette, le composant,
le collage, la face qu'on attrape.

- **Le rayon passe par ce que la projection dessine sous le curseur.** Tant
  qu'on visait au centre, le rayon et la matrice du shader n'avaient qu'à
  s'accorder sur leur AXE, ce qu'ils font par construction. Hors du centre, un
  facteur de champ faux fait viser à côté, de plus en plus loin du milieu. Le
  test projette des points monde par la matrice que reçoit le shader, sur
  trois formats d'écran, et le rayon lancé vers leur pixel doit repasser par
  eux ; un autre part du PIXEL d'un bloc, tel que la fenêtre le compte (depuis
  le haut), et doit toucher ce bloc-là. La mutation « tangente du champ entier
  au lieu de la moitié » passait tous les tests d'avant.
- **Attraper et tirer partent du même rayon.** On attrapait la face au centre
  et on la tirait sous la souris : elle sautait de tout l'écart entre les deux
  au premier mouvement. Attrapée sous un curseur éloigné du centre, elle ne
  bouge plus tant que la souris ne bouge pas.
- **Le bloc visé a son contour**, blanc, un cheveu plus grand que le bloc. Le
  « + » du centre de l'écran est parti : il désignait un endroit où rien ne se
  passait plus.
- **Sur l'inspecteur, la visée se FIGE.** On quitte la scène pour lire la
  fiche ou taper dans le sélecteur de blocs — qui propose le bloc visé en
  tête : l'effacer à ce moment effaçait ce qu'on venait lire. Rien n'agit pour
  autant sur la case figée : un clic sur l'interface est pris par l'interface.
- **Le bouton « pipette » ARME la pipette**, le clic suivant sur la scène la
  prend — le geste de toute pipette de logiciel de dessin. Déclenchée par le
  bouton, elle aurait pris le bloc du BORD de la scène, le dernier que la
  souris a survolé en allant vers lui. Alt + clic prend directement ; Échap la
  range avant de faire quoi que ce soit d'autre, sinon il quitte.

**13 mutations, toutes tuées** — dont les quatre du rayon (sens vertical,
aspect sur la verticale, aspect oublié, tangente entière), que seuls les
tests de jonction voient.

### Un monde vide : les chunks se créent, et un plan pour viser

```bash
cargo test -p tf-anvil --test vide
cargo test -p tf-world --test niveau --test session
cargo test -p tf-ops --test vide --test mobiles
cargo test -p tf-app --test vide --test etat
cargo run --release -p tf-app -- <assets> --monde <save vide> --capture vide.png
```

Demandé pour essayer les outils « sur une base vide » : un monde sans bord
sur les côtés, borné en hauteur par le jeu (−64 à 319). C'est le préréglage
« The Void » des mondes plats, et deux choses y empêchaient tout.

**Rien ne s'écrivait.** Une opération n'engendre pas de chunk — on ne sait pas
générer le terrain —, et dans un monde vide TOUT est absent : un « Remplir »
n'y écrivait rien et le disait. Mais là, le terrain EST du vide, donc le chunk
que le jeu y générerait se sait écrire : `chunk_vide` (`tf-anvil`), fini
(`Status` = `full`), 24 sections d'air du biome du monde, sans éclairage ni
cartes de hauteur — le jeu les refait, comme pour un chunk édité. Il est relu
par le décodeur GELÉ, pas par le code qui l'écrit. Qui a le droit de créer se
décide en UN endroit, `peut_creer` (`tf-ops/src/edition.rs`) : seulement si
`level.dat` dit « plat, et toutes ses couches d'air » (`Niveau::monde_vide`),
seulement la surface, seulement le dossier des blocs, depuis 1.18, et sur une
emprise d'au plus 16 384 chunks — « tout sélectionner » n'écrit pas des
gigaoctets de vide en un clic ; au-delà, l'opération n'écrit que dans ce qui
existe et le compte rendu le dit. Un chunk à mi-génération y est remplacé,
pas sauté : le jeu y aurait de toute façon du vide. La garde du `//move`
passe par la même règle ; les entités d'un collage, elles, se posent partout
dans un monde vide — ce que le jeu générera autour d'elles, c'est du vide.
**L'annulation rend l'ABSENCE** : le
correctif part de ce qui était là — rien —, pas du chunk vide imaginé en
route, donc la région créée disparaît de la copie, et `is_clean` redevient
vrai. Un monde plat « Classique », lui, ne crée jamais rien : un chunk vide y
serait un puits jusqu'au fond du monde.

**Rien ne se visait.** Un rayon qui ne touche aucun bloc ne vise rien — dans un
monde vide, c'est tout rayon. Le **plan de référence** `y = h` joue le rôle
d'un sol : venu d'au-dessus, on vise la case sous lui et l'on pose sur lui,
exactement comme sur un vrai sol (`viser_plan`, `tf-render`). Il s'allume
tout seul dans un monde vide, à la hauteur du point d'apparition ; on le
règle ou on l'allume ailleurs dans l'inspecteur (« PLAN DE RÉFÉRENCE »). **Un
bloc gagne toujours** : le plan n'est qu'un repli, il ne cache ni ce qu'on a
bâti au-dessus ni ce qu'on a creusé dessous. On ne le nomme pas (la pipette
prendrait de l'air) et on ne le casse pas. Il se dessine en grille — une ligne
par bloc sur 65 × 65 autour du regard, une par chunk sur 17 × 17 chunks —, et
un monde qui ne montre rien se cadre sur lui, autour de là où l'on joue :
sans ça, la caméra fixait un cube arbitraire à l'origine, à soixante blocs du
seul repère qu'il y ait. La capture d'une save vide, sans une seule région :
158 segments de plan, la case visée sur le plan, zéro quad.

Les deux moitiés se vérifient ENSEMBLE (`tf-app/tests/vide.rs`) : une save
sans région s'ouvre, un « Remplir » par le fil moteur y crée ses quatre
chunks, le remaillage les montre, l'annulation les retire de l'écran — et la
même chose loin du point d'ouverture, dans une cellule arrivée VIDE en volant,
que le test fait échouer si on ne la laisse pas arriver.

**En chemin, un vrai trou, trouvé en écrivant l'essai du plafond** : une
sélection TOUT entière hors de la carte n'écrit rien, donc la réponse était
« Remplir — rien n'a changé », qui se lit « c'était déjà ça ». Le cas partiel
disait déjà combien de chunks manquaient ; le cas total le dit maintenant
aussi, dans un monde vide (le plafond) comme ailleurs (« jamais générés par le
jeu »).

**55 mutations, toutes tuées** — sur le chunk vide, la lecture de `level.dat`,
la séance, la règle de création et ses cinq conditions, l'annulation, le
plan, sa grille, le cadrage et ce que l'inspecteur en dit. Deux ont d'abord
survécu. « Seul `air` est de l'air » : toutes les fixtures écrivaient
`minecraft:air`, et un plat de `cave_air` ou de `void_air`, tapé à la main dans
un préréglage, n'aurait pas été reconnu vide. Et « la hauteur du plan se déduit de la case visée » : vrai
d'au-dessus, faux d'un bloc vu d'en dessous — aucun test ne lisait le texte
de l'inspecteur ; il y en a un maintenant, qui lit l'image faite.

### L'habit, et la disposition d'Axiom

```bash
cargo test -p tf-app --test habit --test interface --test glyphes
cargo run --release -p tf-app -- <assets> --capture apple.png --mode conception
cargo run --release -p tf-app -- <assets> --capture nuit.png --mode conception --theme nuit
```

La consigne de la reprise : une interface « moderne, aux couleurs sobres, type
Apple ou comme le site », l'application sur le modèle d'Axiom, et la partie
dessin sur celui de Revit ou de SketchUp. La cible entière, point par point
contre la documentation d'Axiom, est dans **`docs/INTERFACE.md`** ; ce qui est
fait :

- **Deux thèmes** (`src/habit.rs`, *Affichage › Thème*) : **Graphite**, le
  mode sombre de macOS — le DÉFAUT depuis l'étape suivante —, et **Nuit**, les
  jetons de `titisite/src/site/app.css` repris tels quels. Pretendard pour le texte (le latin d'Inter, la police du
  site ; le hangeul en plus), Space Mono pour les étiquettes et les nombres,
  icônes Phosphor — embarquées, licences et provenance dans
  `crates/tf-app/polices/`.
- **La disposition d'Axiom** : une barre de menus (*Fichier*, *Édition*,
  *Affichage*) avec le commutateur de mode et le monde ouvert ; le **rail
  d'outils** à gauche, les outils du mode en haut et ce qui s'allume dans la vue
  en bas ; l'**inspecteur en sections repliables** à droite, comme les
  fenêtres d'Axiom ; la **barre d'état** en bas — ce que font les boutons, ce
  que la dernière action a dit, la case visée, le plan de référence réglable
  sans menu, l'état du moteur. « Écrire dans la save » devient le bouton principal, avec sa
  confirmation sous lui.
- **Rien n'a été perdu en route** : les formulaires d'opération se génèrent
  toujours des descripteurs, et les 182 tests de la coque passent sans qu'aucun
  n'ait été retiré — un seul a changé d'assertion, parce que le réglage du plan
  a quitté l'inspecteur pour la barre d'état.

**Le contraste se mesure, il ne s'estime pas.** Un panneau est translucide,
donc ce qu'on lit dépend de ce qu'il y a derrière : chaque texte est mesuré sur
le fond COMPOSÉ, devant une scène blanche et devant une scène noire. Les
couleurs d'Apple ne passaient pas toutes : le gris discret `#8E8E93` à 4,4:1,
le rouge `#FF453A` à 4,3:1, le blanc sur le bleu système à 3,7:1. D'où un gris
plus clair, le rouge à contraste renforcé, et deux bleus — celui qui se lit sur
le fond, celui qu'on remplit —, l'encre et le plein du site.

**14 mutations, toutes tuées** : chacune des couleurs qu'Apple propose et
qu'on a dû changer, le panneau rendu plus transparent, les icônes repassées
derrière le texte, les animations de l'hôte écrasées, le style reposé à chaque
image, les polices jamais posées sur un contexte neuf, les titres et les
fenêtres sans repli, la palette figée sur un thème, le réglage du plan retiré
de la barre d'état, et le voile composé sans son alpha.

### Les outils d'Axiom et de Revit, et l'allure pro d'Apple

```bash
cargo test -p tf-app --test gestes --test outils --test moteur --test interface --test habit
cargo run --release -p tf-app -- <assets> --capture edition.png
cargo run --release -p tf-app -- <assets> --capture mur.png --mode conception --outil Mur
cargo run --release -p tf-app -- <assets> --capture site.png --theme nuit
```

La consigne : « part sur l'interface style Apple moderne pro, et améliore à
fond le moteur avec les nouveaux éléments des deux applications » — Axiom
d'un côté, Revit et SketchUp de l'autre. La cible point par point et l'ordre
de la suite : **`docs/INTERFACE.md`**. Ce qui est fait :

- **Le moteur** (`tf-ops`) : les ensembles de cases (`Forme::Cases`, rangés
  par sections, donc l'étage palette survit à une forme libre), la baguette,
  le pinceau, le mur et la dalle — lignes `ensemble`, `trace` et `baguette`
  du tableau.
- **Les outils d'Axiom** (`gestes.rs`, purs ; ce que l'état en fait dans
  `etat.rs`) : baguette magique et pinceau de sélection — gauche remplace,
  CTRL ajoute, droit retire —, pinceau de peinture (un trait = une
  opération, refusé sur le plan), section Historique qui remonte d'un clic,
  barre de blocs 1 … 9, et UNE table de raccourcis que menus et aide lisent.
- **Les outils de Revit** : niveaux nommés qui portent le plan, mur et dalle
  tracés en polyligne sur le plan, et la longueur d'un segment TAPÉE pendant
  le tracé, comme dans SketchUp.
- **L'allure pro d'Apple, Graphite par défaut** : l'inspecteur à plat, une
  section sous un filet qui se replie d'un clic sur toute la rangée de son
  titre, des titres en demi-gras, des contrôles de 22 points et des coins de
  6. Nuit garde ses cartes et ses petites capitales. Un thème est deux
  tables — `Palette` et `Allure` — et l'interface ne compare jamais deux
  thèmes.

**43 mutations ciblées sur les outils, toutes tuées** : la combinaison des
sélections et le retour à une boîte, le refus d'une boîte trop grande (et
qu'il ne soit pas écrasé), le trait — son bouton, un seul à la fois, la
peinture refusée sur le plan, l'aperçu recalculé —, le choix d'outil, la
saisie chiffrée (zéro, segment d'un bloc), la hauteur du mur sous le
plafond et la dalle sous le plan, les niveaux, la barre de blocs,
l'historique publié et remonté, la répétition des touches tenues, Retour et
Échap, la hauteur du monde selon la version, et le volume de la boîte.
**Trois de plus sur l'allure** : les capitales du site, le repli au clic, la
couleur de la case active. Deux défauts ont été trouvés en relisant AVANT la
campagne — un refus écrasé par un compte, un champ qui portait deux nombres
— et un troisième en regardant une capture : la case active écrivait
l'accent sur le voile d'accent, 3,0:1, une paire qu'aucun test ne mesurait.

### Le type de mur : une définition, ses murs, un seul Ctrl+Z

```bash
cargo test -p tf-ops --test elements --test trace
cargo test -p tf-app --test outils --test moteur --test interface
cargo run --release -p tf-app -- <assets> --monde <save> --mode conception --outil Mur --capture type.png
```

La consigne : « faire le type de mur » — l'étape 1 de `docs/INTERFACE.md`,
« Murs et dalles TYPÉS, rejouables depuis leurs paramètres ». Un TYPE
(`tf-ops/src/elements.rs`) est un gabarit — remplissage, cadre ou bordure,
entraxe des poteaux, épaisseur, hauteur — et chaque mur ou dalle posé garde
son tracé et son type. Les deux vivent dans un document du monde
(`titiforge-elements`), à côté de celui des composants et avec les mêmes
garanties : écrit avec la save, défait avec les blocs, jamais réécrit s'il
est illisible.

- **Changer le type redessine TOUS ses éléments en une entrée.** Le moteur
  rend chaque élément touché avant et après, et n'écrit que les cases qui
  diffèrent — une fenêtre percée à la main dans un mur survit à un changement
  de remplissage, puisque l'ancien rendu n'y posait déjà plus rien qu'on
  réécrive. Deux murs qui se croisent montrent le dernier posé ; en retirer
  un rend à l'autre les cases qu'il couvrait, et à l'AIR le reste — jamais au
  terrain d'avant, que le document ne connaît pas.
- **La coque tient un type EN MAIN** (`TypeEnMain`, `etat.rs`), qui est soit
  un type du monde (un numéro), soit un modèle pas encore posé. Le premier
  tracé crée le type ; la publication du document lui donne son numéro. Un
  modèle que le monde a déjà — même gabarit — est RETROUVÉ au lieu d'être
  recréé sous « Colombage (2) ».
- **Des champs modifiés ne partent pas tout seuls.** « Mettre à jour · 2
  murs » envoie la modification ; « Annuler » la jette ; « Dupliquer » en fait
  un type neuf, pour changer quelques murs sans changer les autres. Tant
  qu'une modification attend, le tracé est REFUSÉ : le mur partirait avec un
  type que le document ne connaît pas, et l'utilisateur croirait avoir posé ce
  qu'affichent les champs. Un nom seul n'empêche rien — le tracé ne lit pas le
  nom.
- **Le document qui change sous la fiche ne réécrit pas sous les doigts.** À
  chaque publication, la fiche adopte les valeurs du document — sauf si
  l'utilisateur avait des modifications en attente, qu'on garde, jusqu'à ce
  que le document les rejoigne (la mise à jour revenue). Une publication qui
  ne change PAS le type ne touche pas aux champs : sinon « oak_log », tapé à
  la main, redevenait « minecraft:oak_log » à chaque mur posé ailleurs.
- **Ce qui est sous le curseur se nomme**, se retire, et donne son type d'un
  clic — l'outil suivant la catégorie, mur ou dalle. La question « quel
  élément occupe cette case ? » se répond SANS rendre les éléments
  (`Trace::contient`), croisée à ce que le rendu pose sur 120 tracés tirés au
  hasard.

Vérifié sur un monde vide : trois murs de deux types et une dalle posés, puis
la fiche lue sur la capture — « Colombage · 2 murs », « sous le curseur :
mur n° 2 « Colombage » », « Prendre son type ». Vingt-trois mutations sur
le moteur, trente et une sur l'état et sept sur le fil, toutes tuées (§ 1).

### Le rectangle, les lettres d'outil, la distance au tirage

```bash
cargo test -p tf-app --test gestes --test outils --test etat
cargo run --release -p tf-app -- <assets> --monde <save> --mode conception --outil Mur --capture rect.png
```

L'étape 2 de `docs/INTERFACE.md`. Tout est de la coque : le moteur reçoit un
mur fermé de quatre points, comme si on les avait cliqués.

- **R bascule le tracé en RECTANGLE.** Deux coins opposés suffisent — le
  second pose le mur FERMÉ, ou la dalle —, et le coin ne se couche pas sur
  l'axe : en polyligne c'est une aide, ici ce serait un rectangle aplati
  qu'on n'a pas demandé. Un rectangle d'une case de large devient un segment,
  d'une case un poteau ; il part ouvert, puisqu'un mur fermé sur deux points
  repasserait sur lui-même. La bascule REFUSE de jeter une polyligne de plus
  d'un point, en le disant : perdre dix clics sur une touche est la faute
  qu'on ne pardonne pas à un outil.
- **« 5,3 » puis Entrée** pose une pièce de cinq sur trois depuis le premier
  coin, du côté où montre la souris ; les deux bouts comptent, comme pour une
  longueur. La virgule (ou le point-virgule, à sa place sur un clavier
  AZERTY) ne sépare qu'en rectangle : ailleurs, deux dimensions n'ont pas de
  sens, et l'outil le dit au lieu de les ignorer. Le plafond de saisie vaut
  pour CHAQUE dimension.
- **Une lettre par outil**, qui prend l'outil ET passe dans son mode :
  C, B, U en Édition (boîte, baguette, pinceau) ; P, O, E, I, M, N, G en
  Conception (tirer, poser, casser, peindre, mur, dalle, composant) ; Ctrl+V
  prend « Coller ». **Aucune lettre de vol sans Ctrl** (`LETTRES_DE_VOL` :
  w, a, s, d, z, q) : le vol se lit par la position PHYSIQUE de la touche, les
  raccourcis par la lettre, et une touche prise par un raccourci ne vole
  plus — Z sur un AZERTY ferait avancer ET changer d'outil. Tab n'est pas
  disponible : egui-winit le mange, toujours.
- **Le tirage accepte une distance.** Une face attrapée et relâchée sans
  bouger reste EN MAIN : on déplace et on clique, ou on tape « 7 » puis
  Entrée — sept blocs exactement, dans le sens où l'on tirait. Un tirage qui a
  bougé part au relâchement, comme avant, sauf si des chiffres attendent.
  Échap lâche le tirage AVANT d'effacer la saisie, et changer d'outil ou de
  mode le lâche aussi, la sélection de départ rendue : un tirage orphelin
  pousserait une face au clic suivant, sur un autre outil.

### Les ouvertures : une porte vit DANS son mur

```bash
cargo test -p tf-ops --test ouvertures --test elements
cargo test -p tf-app --test outils --test interface
cargo run --release -p tf-app -- <assets> --monde <save> --mode conception --outil porte --capture porte.png
```

Une OUVERTURE est la troisième catégorie d'élément typé
(`Categorie::Ouverture`, `elements.rs`). Son type dit le genre — porte ou
fenêtre —, le bloc qui la bouche (aucun : un passage), si une vitre se relie
à ses voisines, la largeur, la hauteur et l'allège. L'élément ne garde que
son mur HÔTE, le pan, le rang de sa première case le long du pan, et deux
bascules : tournée de l'autre côté, charnière de l'autre côté.

- **Elle n'a pas de blocs à elle : elle perce ceux de son mur.** Le rendu
  d'un mur passe par ses ouvertures dans l'ordre où elles ont été posées :
  l'épaisseur entière devient de l'air, puis la porte ou la vitre se pose
  dans la rangée du milieu — une porte avec ses DEUX moitiés, ou pas du
  tout. Changer le type du MUR redessine donc ses ouvertures avec lui ; le
  retirer les emporte, dans la même entrée, et le compte rendu le dit
  (« 2 ouverture(s) emportée(s) avec le mur ») ; un seul Ctrl+Z rend le
  mur, ses portes et le document.
- **La porte suit la règle du jeu, pas une règle à nous.** `facing` est le
  côté vers lequel elle s'ouvre — à droite du sens du pan, vu du dessus, à
  gauche si elle est tournée. Deux battants prennent `hinge=left` et
  `hinge=right` pour que les charnières tombent aux BORDS, comme le jeu les
  pose quand on place une porte contre une autre (`DoorBlock::getHinge`,
  relu pour l'occasion) ; « charnière de l'autre côté » les échange. Une
  vitre se relie selon l'axe du mur : posée seule, elle s'afficherait en
  poteau tant qu'aucun voisin ne change.
- **Elle ne mord jamais sur un jambage.** Le carré d'un mur en coin déborde
  d'une demi-épaisseur : une ouverture qui y mordrait percerait le mur d'à
  côté. À la pose c'est un refus qui dit la place qu'il faut — « il faut un
  pan DROIT d'au moins 12 case(s) — 1 de jambage à chaque bout », pour une
  fenêtre de dix ; une ouverture DÉJÀ posée dont le type s'élargit, ou dont
  le mur s'épaissit, se serre entre les jambages et ne perce plus que ce
  qui reste.
- **Le curseur désigne le pan et CENTRE l'ouverture**, serrée entre les
  jambages ; une largeur paire penche dans le sens du pan. Au croisement de
  deux murs, on perce le DERNIER posé — celui qu'on voit. La vue montre la
  baie qui partirait, en ambre, et pour une porte une flèche qui sort du
  seuil du côté où elle s'ouvre ; le clic droit la tourne.
- **Le pack décide de ce qui est une porte et de ce qui se relie.** Les
  valeurs que `blockstates.json` déclare (`Blockstate::valeurs`, lues dans
  les `variants` comme dans les `multipart`) disent qu'un bloc est une porte
  — il a `half` et `hinge` — et qu'une vitre se relie : ses quatre
  connexions acceptent `true`, ce qui écarte un muret, dont les côtés
  prennent `low` ou `tall`. La fiche refuse une « porte » de pierre en le
  disant, coche ou décoche « relier » d'office quand le bloc change, et
  grise la case pour un bloc qui ne se relie pas. Sans pack, elle ne
  prétend rien savoir.
- **Le document passe en version 2 dès qu'il porte une ouverture**, ou un
  seul type d'ouverture. Sans, il s'écrit toujours en version 1 : un éditeur
  d'avant relit tout ce qu'il comprend, et refuse en disant « plus récent »
  ce qu'il ne comprend pas. Une ouverture qui ne désigne pas un vrai pan —
  mur absent ou posé APRÈS elle, autre dimension, pan en biais, dalle pour
  hôte, début au-delà du pan — fait refuser le document ENTIER : la lire
  ferait percer des murs que personne n'a visés.

Vérifié sur le monde vide aux murs typés : la fiche lit « mur n° 2, pan
n° 1 · 1 × 2 bloc(s) », la baie ambre tombe au pied du mur sous le curseur,
et la flèche sort perpendiculaire au mur. Trente-six mutations sur le moteur
et onze sur la coque (§ 1).

### Les toits : une emprise, et des marches que le jeu ne recalcule pas

```bash
cargo test -p tf-ops --test toits
cargo test -p tf-app --test outils
cargo run --release -p tf-app -- <assets> --monde <save> --mode conception --outil toit --capture toit.png
```

Un TOIT est la quatrième catégorie d'élément typé (`Categorie::Toit`,
`tf-ops/src/toit.rs` pour le calcul, `elements.rs` pour le type et le
document). Son type dit la FORME — à deux pans, à croupe, en appentis —, les
escaliers qui le couvrent, le bloc du faîtage (une dalle, d'ordinaire), celui
des pignons (aucun : ouverts) et le débord, de 0 à 4. L'élément ne garde que
son EMPRISE, la hauteur de son plan et son sens.

- **Une emprise se trace comme une dalle**, et couvre les mêmes colonnes :
  un toit et une dalle tracés sur les mêmes points se superposent exactement.
  Le débord l'élargit en TCHEBYCHEV — chaque rangée s'étale de chaque côté et
  sur autant de rangées —, donc il fait le tour des angles au lieu de
  s'arrêter à leurs deux côtés.
- **Le rang d'une colonne dit combien de marches la séparent du bord**, et
  chaque forme a SA distance : la croupe prend la distance de Tchebychev au
  dehors — exacte en deux passes de masque (Rosenfeld et Pfaltz), aucune
  approximation de chanfrein —, les deux pans la distance le long d'UN axe,
  course par course, l'appentis un plan qui part de son bord bas. Une marche
  monte d'une case par rangée : la pente est celle du dessin d'un escalier,
  45°. C'est ce qui oblige Tchebychev pour la croupe : en distance de
  Manhattan, l'arêtier et la noue sortiraient en marches de deux cases au lieu
  d'une diagonale.
- **Le `facing` regarde l'amont, et un départage se fait EN TOURNANT.** Une
  colonne qui a un seul voisin plus haut le regarde ; deux voisins
  perpendiculaires plus hauts — une noue — donnent le premier dans le sens
  horaire de la paire ; sans amont, la marche tourne le dos à la pente, et
  deux pentes perpendiculaires — un angle, un sommet — se départagent de même.
  Un départage dans l'ORDRE d'une liste n'est pas invariant par rotation : sur
  le sommet d'une croupe carrée, prendre la première direction de
  « nord, est, sud, ouest » tournerait deux marches de la même façon, d'où
  deux marches droites et deux en coin — un sommet bancal. En tournant, les
  quatre regardent chacune sa voisine horaire et prennent toutes la forme
  extérieure : une POINTE. Les quatre angles d'une croupe sortent pareils, et
  tourner l'emprise d'un quart de tour tourne le toit, sans rien d'autre.
- **Chaque marche porte déjà la forme que le jeu lui recalculerait.** Un
  escalier prend `straight`, `inner_*` ou `outer_*` selon ses voisins
  (`StairBlock.getStairsShape`), et le jeu la RECALCULE au premier voisin qui
  change : une forme posée autrement que la sienne sauterait au premier bloc
  touché à côté. La forme s'applique donc par la règle du jeu, sur les seuls
  escaliers du toit, et le test la vérifie contre une transcription
  INDÉPENDANTE de `getStairsShape`, écrite depuis le code du jeu et non depuis
  `toit.rs` — dix emprises faites à la main et quarante polygones tirés d'une
  graine, sous les trois formes, les quatre orientations et trois débords :
  **plus de 50 000 marches**, chacune stable. Un arêtier porte des marches
  extérieures, une noue des marches intérieures, sans qu'aucune règle ne le
  dise : c'est ce que la règle du jeu fait d'un toit bien tourné.
- **Une rangée impaire au sommet prend le faîtage** — une case qui descend des
  deux côtés n'a pas de sens à regarder —, une rangée paire se rejoint dos à
  dos. Un toit de deux cases de profondeur n'a AUCUN amont : c'est le dehors
  qui dit où descendre, un voisin absent comptant comme plus bas.
- **Les pignons bouchent sous les pans**, sur le CONTOUR de l'emprise — pas
  sur le débord, qui reste en l'air —, du plan jusqu'à la case sous la
  marche : les deux triangles d'un toit à deux pans, le mur haut d'un
  appentis en plus, rien sur une croupe, dont tout le contour est au pied des
  pans. Au plafond comme au fond du monde, ce qui tombe dehors n'est pas posé
  et ne compte pas pour la forme des voisines — le jeu n'y verrait rien non
  plus.
- **Le coût se dit avant de construire.** Plus de 2 097 152 colonnes dans la
  boîte de l'emprise : refusé AVANT la moindre réservation, en disant qu'un
  toit couvre un bâtiment et qu'un sol se fait en dalle. Puis la borne en
  octets, par colonne de sections, comme le reste du moteur. L'EMPRISE de
  l'élément — la boîte qui contient tout ce qu'il pose — se calcule sans rien
  construire, depuis la seule boîte du tracé : le plus haut rang possible se
  lit sur elle — la moitié du plus petit côté pour une croupe, la moitié de
  la pente pour deux pans, la pente entière pour un appentis. Et
  « l'élément couvre-t-il cette case ? » répond par une lecture de colonne et
  une dichotomie sur les pignons, sans rendre le toit.
- **Le document passe en version 3 dès qu'il porte un toit**, ou un seul type
  de toit (`VERSION_TOITS`) ; sans, il s'écrit dans la version d'avant, donc
  un éditeur d'avant relit tout ce qu'il comprend. Une forme ou un sens
  inconnus font refuser le document entier.
- **Dans la coque**, l'outil « Toit » (T) trace l'emprise en polyligne ou en
  rectangle sur le plan, dont la hauteur est celle des marches du contour —
  le haut des murs. La section « Type de toit » choisit la forme, les
  escaliers, le faîtage, les pignons et le débord ; « Sens » met le faîtage
  est-ouest ou nord-sud, ou laisse l'emprise décider — il court alors dans la
  longueur, est-ouest à égalité. En rectangle, la vue montre le toit DEBOUT
  pendant le tracé : égouts, faîtage, arêtiers, pignons ou bord haut, à la
  hauteur où il montera, et un test croise ce filaire avec le rendu du moteur
  sur les trois formes, les deux parités et du débord.
- **Le pack dit ce qui est un escalier**, et il faut les CINQ formes du jeu.
  Le serveur a des escaliers à lui qui ne connaissent qu'un `shape=outer`
  (une écriture par coin, piège des règles de rotation) : leur donner
  `outer_right` écrirait un état qui n'existe pas. La fiche refuse en le
  disant, et sans pack elle ne prétend rien savoir.

### La vue en plan : orthogonale, coupée au niveau, et l'aplat de ce qu'elle tranche

```bash
cargo test -p tf-render --test plan
cargo test -p tf-app --test plan
cargo run --release -p tf-app -- <assets> --monde <save> --mode conception --vue plan --capture plan.png
cargo run --release -p tf-app -- <assets> --monde <save> --vue coupe --capture coupe.png
```

F5 — la touche qui change de vue dans le jeu —, le bouton plan au pied du
rail, ou Affichage › Vue en plan. Un second F5 rend le vol tel qu'on l'avait
laissé : le plan a son propre cadrage (`VuePlan` : un centre, une
demi-hauteur, un cap), et le vol n'est pas touché pendant qu'on y est.

- **Une projection ORTHOGONALE, à la verticale, le nord en haut.** Ce qui est
  haut n'y est pas plus gros — mesuré au pixel : un bloc à sept de haut et un
  bloc au sol couvrent chacun 256 pixels, quand le même œil en perspective
  leur en donne 120 contre 49. La caméra porte trois champs de plus — `haut`,
  `ortho`, `coupe`, le reste par `Camera::default` — et UNE base
  (`Camera::base`) sert à la matrice comme au rayon d'un pixel
  (`Camera::rayon`). En orthogonale le rayon part DU PIXEL, parallèle au
  regard : parti de l'œil, il passerait au centre de l'image quel que soit le
  pixel cliqué. Un test sans GPU prend un point sur le rayon de quatre
  pixels, le projette par la matrice et exige qu'il retombe sur son pixel —
  en perspective, en plan, en plan tourné, sous trois formats d'image : une
  jonction se croise, elle ne se relit pas.
- **Coupée un bloc et demi au-dessus du niveau**, là où un plan d'architecte
  coupe : à travers les murs, sous les toits. Le shader jette ce qui dépasse
  et remplit d'un aplat hachuré — le POCHÉ — tout fragment vu DE DOS. La
  surface du mailleur est fermée : sans coupe, une face de dos ne gagne
  jamais le test de profondeur, donc elle ne se voit que là où la coupe a
  OUVERT un solide. Pas un octet de plus dans le maillage, pas de couvercle à
  calculer, pas de seconde passe. Vu d'en haut, les faces latérales sont de
  chant : l'aplat vient du DESSOUS — le fond du solide, le plafond d'une cave.
  Mesuré sur un pilier coupé : l'aplat couvre exactement les seize pixels de
  sa case, et pas un de plus.
- **Un bloc-modèle se coupe pareil** — une dalle à cheval sur la coupe se
  remplit —, mais pas un bloc PLAT, rail ou tapis : il n'a pas d'intérieur,
  et la face qu'on voit de dos est celle qu'on voit de face. Le shader des
  modèles le sait par un bit de la face, et un test exige qu'un plat soit
  dessiné sans un pixel d'aplat. Les fluides se coupent sans poché — une eau
  tranchée n'est pas un mur. Les LIGNES ne se coupent jamais : un contour de
  sélection plus haut que la coupe reste à l'écran, et c'est pour lui que le
  plan proche de la vue en plan est au-dessus du monde et pas à l'œil.
- **On y entre centré sur ce qu'on regardait**, au zoom qui montrait la même
  chose — la distance au point visé fois la tangente du demi-champ, bornée
  de 4 à 2 048 blocs. Changer de monde en sort : le plan regardait les
  coordonnées de l'ancien.
- **Les gestes gardent leur sens.** Molette roulée = zoomer VERS le curseur
  (le point sous la souris ne bouge pas), enfoncée = pivoter le plan, + Maj
  = glisser — le sol suit la main au pixel près —, ZQSD/WASD glissent dans le
  sens de l'écran. Un test croise les axes de l'état (`VuePlan::axes`) avec
  la base de la caméra, par le rayon qui touche le sol : ce que l'état
  appelle « en haut » est en haut de l'image.
- **Viser vise sous la coupe.** `relever_vise` ignore ce que la coupe a ôté —
  un toit au-dessus du curseur ne cache plus le sol qu'on voit — et porte
  jusqu'au fond du monde : la portée du vol, 64 blocs, ne descendrait pas de
  l'œil au sol. Tracer un mur en plan est donc le geste de Revit, inférence
  comprise. Le contre-témoin est dans le test : sans coupe, le même clic
  touche le toit.
- **Sans niveau**, c'est une vue de dessus sans coupe, centrée sous l'œil, et
  le message le dit. **Couper la vue 3D au niveau** (Affichage) applique la
  même coupe au vol : regarder dans un bâtiment sans lui ôter son toit.
- **Un défaut ancien, sorti en écrivant ces tests** : le pas de côté du vol
  était le côté GAUCHE depuis le début. `D` faisait aller à gauche, et le
  panoramique tirait le monde à l'inverse de la main ; aucun test ne
  regardait le SENS d'un pas de côté, seulement qu'il restait horizontal.
  C'est « le panoramique suit la main dans les deux vues » qui l'a attrapé.
  `cote_droit` (`controles.rs`) est la seule définition, et un test la croise
  à la base de la caméra — ce que l'écran montre — sous quatre caps et quatre
  pentes.
- **Quarante-six mutations, toutes tuées** : la projection (aspect oublié,
  profondeur inversée), l'œil orthogonal tourné vers la scène, le rayon à
  rebours ou aux axes échangés, chaque ligne des trois shaders (coupe
  inversée, jamais active, poché absent, normales inversées, le `w` de l'œil
  ignoré, le bit du plat), et dans l'état le zoom vers le centre, le
  panoramique à rebours dans chaque vue, le cap du vol au lieu du nord, le
  plan proche à l'œil, la visée qui voit à travers la coupe ou part de l'œil,
  le plan qui survit au changement de monde.

### Le lasso, déplacer à la souris, couper

```bash
cargo test -p tf-app --test lasso
cargo test -p tf-ops --test forme_libre
cargo test -p tf-app --test etat deplac
cargo run --release -p tf-app --example lasso [-- --pack <assets>]
```

Trois gestes d'Axiom qui manquaient, et tous trois portent la FORME de la
sélection jusqu'au moteur.

- **Le lasso** (L, en Édition). On entoure à main levée ; au lâcher, la
  sélection prend ce qui est PLEIN et VU à l'intérieur du contour — pas tout
  ce qui est derrière. Gauche remplace, Ctrl ajoute, droit retire, comme la
  baguette et le pinceau. La fiche règle la PROFONDEUR (1 à 64 blocs sous la
  surface vue — un : la peau) et « prendre aussi fleurs, herbes, torches ».
  En plan, il prend les COLONNES entourées, depuis la coupe : un lasso sur le
  plan d'un étage prend ses murs, pas le toit qu'on ne voit pas. Un contour
  trop petit ou qui ne voit rien le DIT et ne touche pas à la sélection.
- **Ce qui est vu, et seulement ça.** Un rayon par pixel ne passerait pas :
  un lasso plein écran en 1600 × 900, c'est 1,4 M de rayons. Le relevé SÈME
  des rayons sur une grille (au plus 160 000, le pas s'élargit au-delà), puis
  DIFFUSE de case en case : une voisine pleine dont le centre se projette
  dans le contour est vue si UNE de ses faces exposées voit l'œil. La
  vérification part de la FACE et s'arrête à l'ŒIL — partie du centre, elle
  heurtait les voisines du même plan, et un sol vu à plus de 45° sortait en
  pointillés ; prolongée au-delà de l'œil, elle trouvait le mur du DOS, et
  dans une pièce rien n'était vu. Deux défauts, deux tests nés de leur
  découverte (`un_sol_vu_en_biais_se_prend_en_entier`,
  `dans_une_piece_le_mur_du_dos_ne_cache_rien`).
- **Ce qui le rend utilisable : l'EMPRISE.** Un rayon qui ne touche rien
  marchait jusqu'au bout de la portée, 2 000 blocs, en lisant le monde à
  chaque pas. L'emprise est la boîte des sections qui portent autre chose
  que de l'air (`Monde::emprise_pleine`, 1 à 2 ms) : chaque rayon y entre
  d'un bloc avant et en sort d'un bloc après. Croisé sur quatre scènes : les
  MÊMES cases avec et sans emprise, pour vingt fois moins de lectures sur le
  mur du fond. Et un test exige qu'aucune case pleine ne soit hors de
  l'emprise, chacune de ses faces touchant du plein à moins d'une section.
  Mesuré au même build (`--example lasso`, médiane de 5, 1600 × 900) :

  | Scène | sans emprise | avec | rayons | cases |
  |---|---:|---:|---:|---:|
  | une façade de près | 108,5 ms | **30,9 ms** | 147 228 | 560 |
  | l'écran entier, en biais | 3 055 ms | **192 ms** | 324 757 | 160 563 (pas de 3) |
  | l'écran entier, en plan | 628 ms | **33,2 ms** | 117 449 | 65 536 |

  Les cases déjà vues se marquent dans un bitset par section (`Vus`), pas un
  `HashSet` de triplets — c'est ce qui a fini de ramener le pire cas sous
  les deux cents millisecondes.
- **Déplacer** (V, en Conception). On attrape une face de la sélection et on
  la fait GLISSER le long de son axe, accrochage et saisie chiffrée compris
  (« 7 » puis Entrée) ; le contour suit la souris et la boîte de départ
  reste en filigrane. Au lâcher, `//move` du contenu — de la FORME : un
  lasso déplace ce qu'il a entouré, pas sa boîte (`deplacer_dans`). Ce qui
  est hors de la forme n'est ni effacé au départ ni écrit à l'arrivée, même
  quand l'air voyage avec : l'air hors forme porte un marqueur
  (`HORS_FORME`) que la pose saute. Les coffres et les entités ne partent
  que si leur case est dans la forme — un cadre, par le MUR qui le porte.
  Les cases de la sélection glissent du même décalage, sans attendre le fil
  (`Ensemble::decale`, par renommage de sections quand le pas est multiple
  de seize, croisé au décalage case par case).
- **Couper** (Ctrl+X, *Édition › Couper*). Copier puis vider, en UNE entrée
  de journal (« Couper la sélection ») : un Ctrl+Z rend les blocs, et le
  presse-papiers garde l'extrait. Une coupe refusée — trop grande pour être
  copiée — ne touche ni au monde, ni au journal, ni au presse-papiers.
- **Copier, coller et exporter prennent la forme.** Un lasso copié ne colle
  que ce qu'il a entouré, et « coller aussi l'air » n'écrit que l'air de la
  FORME : hors d'elle, l'extrait porte de l'air, mais l'écrire viderait tout
  un pavé autour de ce qu'on colle. Le presse-papiers du fil garde les cases
  hors forme, qui deviennent transparentes au collage — tourné compris, la
  forme tourne avec l'extrait. Un export suit la même règle : de l'air
  autour, pas la boîte entière.
- **Une forme qui remplit sa boîte REDEVIENT une boîte** (`poser_cases`) :
  un lasso rectangulaire sur un sol plat rend une sélection en boîte, qui
  garde tous les gestes d'une boîte. Les tests le savent et comptent la
  sélection par ce qu'elle couvre.
- **Quarante mutations, toutes tuées** — trois après coup, par un test
  écrit pour elles : la décimation du contour, le balayage et son compte,
  l'épaisseur (une couche de trop, un vide sauté), l'axe du sol en plan,
  l'emprise (entrée sans marge, sortie non bornée, axes croisés, sections
  mixtes sautées), le bitset des cases vues (division tronquée, mémo sans
  clé), chaque garde de la face vue (faces couvertes, centre, au-delà de
  l'œil, aucune vérification), la coupe ignorée par le prédicat — que
  l'emprise rognée masquait —, le contour qui ne glisse pas, le filigrane,
  le sens et la nature du déplacement, les cases qui ne suivent pas, la
  forme ignorée à l'effacement, à la pose de l'air, à la restriction, aux
  coffres, aux entités et à l'export, les deux chemins de
  `Ensemble::decale`, et le presse-papiers de la coupe et de son masque.

### Remplacer par nom en gardant l'état : chêne → sapin

```bash
cargo test -p tf-ops --test renommer
cargo test -p tf-app --test regles essence
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,60,0,31,90,31" --essence minecraft:oak_planks minecraft:spruce_planks --pack %APPDATA%\.minefield_1_18
```

Deux opérations au catalogue, donc dans la palette (`//replace`) et dans
l'inspecteur sans une ligne d'interface :

- **« Remplacer en gardant l'état »** — le `//replace oak_stairs
  ^spruce_stairs` de WorldEdit : un escalier de chêne tourné au nord devient
  un escalier de sapin tourné au nord. Des propriétés tapées au départ
  FILTRENT (`oak_stairs[half=top]` ne prend que ceux du haut) ; à l'arrivée,
  elles S'IMPOSENT (`spruce_stairs[waterlogged=false]` assèche en
  renommant). Un bloc renommé en lui-même sans rien imposer est refusé, en
  disant ce qui changerait quelque chose.
- **« Changer d'essence »** — un EXEMPLE suffit : planches de chêne →
  planches de sapin, et tout ce dont le nom porte le MOT « oak » suit —
  escaliers, dalles, portes, barrières, bûches, et les `minefield:*`, qui
  restent des `minefield:*`. L'essence se lit en retirant les mots communs
  en tête et en queue (`dark_oak_log → birch_log` donne `dark_oak → birch`) ;
  un ajout (`oak_log → stripped_oak_log`) ne dit pas de substitution et est
  refusé.

Ce que la règle fait des propriétés, et pourquoi :

- celles que l'arrivant DÉCLARE passent si leur valeur lui est connue ;
- les autres ne passent qu'entre blocs de la même FAMILLE (mêmes noms de
  propriétés déclarés) : un escalier inondé reste inondé en sapin,
  `waterlogged` n'étant déclaré par aucun des deux — il ne change pas le
  modèle —, mais devenu planche il perd `facing`, `half`, `shape` et l'eau.
  Une propriété jetée ne s'écrit pas « pour le cas où » : le jeu l'ignorerait,
  l'entrée de palette resterait, et tout `//replace` exact la raterait.

Les points qui le rendent sûr :

- **Le pack dit ce qui EXISTE.** L'essence CALCULE des noms : `oak → spruce`
  sur `dark_oak_planks` donne `dark_spruce_planks`, qui n'existe pas — et le
  jeu remplace un identifiant de bloc inconnu par de l'air au chargement. Elle
  n'écrit que ce que le pack connaît, laisse le reste tel quel et le NOMME
  (« SANS ÉQUIVALENT dans le pack, laissés tels quels : dark_oak_planks →
  dark_spruce_planks ») ; sans pack, elle REFUSE avant d'écrire. Le fil moteur
  ATTEND la dérivation pour ces deux opérations (`Cout::pack`), comme pour
  une rotation : un résultat qui dépendrait de l'heure du clic ne serait pas
  rejouable.
- **Les étages du cœur.** Une section couverte réécrit ses ENTRÉES de
  palette, sans toucher un indice et sans dédoublonner ; une bordure ou une
  forme partielle lit ses cases. Croisé case par case à la règle pure, sur
  une sélection alignée (étage palette seul), une bordure (étage bloc), une
  forme, et un damier qui remplit sa section — sa boîte est la section, la
  portée la couvre, et une case sur deux reste pourtant hors de la forme.
- **Le coffre reste.** La jonction retire la block entity d'une case qui
  change d'état — juste pour un `//set`, faux pour un renommage : le texte
  d'un panneau de chêne devenu sapin appartient au bloc. Une opération le
  déclare (`garde_entites`) ; le témoin est un `//replace` sur la même case,
  qui l'écrase. Limite assumée : un renommage qui change la NATURE du bloc
  (coffre → tonneau) garde une block entity que le jeu n'ouvrira pas à sa
  place. La garder n'est jamais destructif, la retirer l'est — et
  « Remplacer » fait le changement de nature proprement.
- **Une décision sur un NOM a besoin de l'interner du fil.** Un état que ce
  chunk fait découvrir n'existe que dans la copie d'interner du fil qui le
  décode : `Operation::appliquer_nommee` la reçoit. Toutes les autres
  opérations passent par le défaut, qui renvoie à `appliquer`.
- **Essayé sur un monde.** Le monde de démonstration des toits, avec le
  codex du serveur, toute la zone (2,7 M de cases) : `oak_log` et
  `oak_planks` passés au sapin, **539 blocs en 8 ms**, trois sections à
  l'étage palette et aucune à l'étage bloc — et les toits en chêne NOIR
  laissés tels quels et NOMMÉS, `dark_spruce_slab` et `dark_spruce_stairs`
  n'existant pas. Le piège du nom calculé, sorti au premier essai.
- **Vingt-huit mutations, toutes tuées** — deux après coup, par un test écrit
  pour elles : l'étage palette pris malgré une forme partielle (la portée
  resserrée sur la forme masquait le cas : il fallait une forme qui couvre sa
  section de bout en bout), et la palette non rétablie quand aucune case n'a
  changé (invisible à travers la jonction, qui ne réencode pas une section
  « Rien » : le contrat se vérifie sur la section). Les autres : le filtre, la
  famille (toujours, jamais), la valeur non vérifiée, l'arrivant inconnu,
  l'imposée sans retrait, le non-changement écrit, la garde d'existence, la
  substitution d'un seul mot, la sous-chaîne au lieu des mots, le préfixe au
  lieu du nom, l'espace de noms, la queue commune, l'ajout pris pour une
  substitution, le compte de l'étage palette, la forme case par case, les
  coffres, les témoins, le « sans équivalent » tu, l'essence sans pack, la
  forme, le compte et la portée à l'exécution, le non-changement à la
  construction, le pack et le bilan dans la coque.

### Sculpter : ajouter, creuser, lisser au pinceau

```bash
cargo test -p tf-ops --test executer ajouter
cargo test -p tf-ops --test relief forme
cargo test -p tf-app --test outils -- sculpture ajouter_suit creuser_se_suspend
cargo test -p tf-app --test moteur sculpture
cargo run --release -p tf-app -- ../titisite/public/codex --capture sculpter.png --mode conception --outil sculpter
```

Les pinceaux de sculpture d'Axiom, sous UN outil de Conception
(« Sculpter », **K**) dont les boutons choisissent le geste :

| Bouton | Geste | Opération du catalogue | Case suivie |
|---|---|---|---|
| gauche | **ajouter** le bloc en main | « Ajouter » — l'AIR seul se remplit | celle où l'on POSERAIT |
| droit | **creuser** | « Peindre » d'air — ce qui est bâti se vide | celle qu'on CASSERAIT |
| Ctrl + gauche | **lisser** le terrain | « Lisser », dans la FORME du trait | celle qu'on casserait |

Ctrl et non Maj : Maj fait descendre le vol, et lisser en tombant ne sert à
personne.

- **Un geste, une opération du catalogue — et aucune de neuve pour
  creuser.** Creuser est une PEINTURE d'air : le masque de « Peindre » laisse
  l'air où il est, donc le trait n'écrit que ce qu'il retire. « Ajouter » est
  le contraire exact de « Peindre », le même masque retourné : les TROIS airs
  (`air`, `cave_air`, `void_air`) se remplissent, rien de bâti ne bouge, et
  le compte annoncé est le compte réel — croisé case par case contre la
  lecture d'avant, sur une poche qui porte les trois. Il est dans la palette
  sous `//replace air`, à côté de la peinture (`//replace !air`).
- **Lisser accepte une forme, et la forme ne borne que l'ÉCRITURE.** La carte
  de hauteurs se calcule toujours sur toute la sélection, élargie du rayon —
  sinon le bord du trait se lisserait contre ce qu'on n'a pas lu, la leçon de
  `//smooth`. `Lissage::forme` ne retient que les cases écrites. Croisé au
  lissage ENTIER par l'exécuteur, sur une marche de huit blocs et une boule
  qui en couvre une partie : dans la boule, les mêmes blocs case par case ;
  hors d'elle, ceux d'avant — et le test exige que le lissage entier ait
  écrit des DEUX côtés, sinon il ne prouverait rien.
- **Ajouter suit la case où l'on POSERAIT.** La matière avance devant la
  surface visée ; suivre la case visée remplacerait la surface au lieu de la
  faire avancer, et « Ajouter » n'y écrirait rien, puisqu'elle n'est pas de
  l'air. C'est aussi le seul geste qui commence sur le plan de référence :
  dans un monde vide, c'est là que la matière naît. Creuser et lisser
  travaillent ce qui est bâti : sur le plan ils refusent de commencer (« rien
  à creuser : c'est le plan de référence ») et un trait commencé s'y
  SUSPEND, comme la peinture. Sans l'accrochage : un pinceau qui sauterait
  vers un alignement ne suivrait plus la main.
- **Un trait est UNE opération, et l'historique dit le GESTE.**
  `Commande::Sculpter` passe par `appliquer_sous` avec « Sculpter ·
  creuser », jamais « Peindre » : c'est ce que l'utilisateur a fait. Les cases
  du trait partent en `Forme::Cases`, jamais sa boîte, et un Ctrl+Z défait le
  trait entier. Le lissage emporte les réglages de la fiche (rayon, passes),
  dont les champs viennent du descripteur de « Lisser », bornes comprises.
- **Chaque geste a une opération qui prend une forme** : un test le relie au
  catalogue (`cout.forme`). Sans elle, l'exécuteur écrirait le trait dans sa
  boîte.
- **Seize mutations, toutes tuées** : la forme ignorée en montant, en
  descendant, ou non passée par l'exécuteur ; « Ajouter » qui remplit tout,
  ou ne connaît que l'air ordinaire ; « Lisser » qui refuse la forme ; ajouter
  qui suit la case visée, au départ comme au prolongement ; creuser qui
  commence sur le plan ; Ctrl qui passe avant le bouton droit ; creuser qui
  pose le bloc en main ; le lissage qui oublie la fiche ; le trait parti en
  boîte ; le journal qui ne nomme pas le geste ; creuser qui passe par
  « Ajouter » ; le plan qui ne dit plus pourquoi il refuse.
- **Pas d'aperçu du RÉSULTAT.** Le trait se voit par son contour — ambre
  pour ajouter, rouge pour creuser, bleu pour lisser — et part au moteur au
  relâchement ; montrer le terrain lissé AVANT d'écrire demanderait de
  rejouer l'opération dans la scène, ce que rien ne fait encore.


### Tourner, retourner, dupliquer : la sélection SUIT

```bash
cargo test -p tf-ops --test pivot
cargo test -p tf-ops --test mobiles -- tourner miroir copier_vers_une_forme
cargo test -p tf-ops --test forme_libre copier_vers
cargo test -p tf-app --test etat -- ctrl_ une_forme_libre_tourne dupliquer sans_selection un_geste_en_main avec_coller le_journal
cargo test -p tf-app --test moteur -- tourner retourner dupliquer
```

Le *Rotate*, le *Flip* et la duplication d'Axiom, au clavier, sur la
sélection — boîte ou forme libre :

| Raccourci | Geste | Opération du catalogue | La sélection |
|---|---|---|---|
| Ctrl+R | tourner d'un quart de tour, sens horaire vu d'en haut | « Tourner sur place » (`pivoter`, `//rotate`) | tourne autour de son centre |
| Ctrl+M | retourner le long du REGARD | la même, avec un miroir (`//flip`) | reste où elle est |
| Ctrl+J | dupliquer à côté, vers où l'on regarde | « Copier vers », d'un pas de sa taille | glisse sur la copie |

La rangée « Placer » de la fiche Sélection porte les mêmes gestes, plus le
quart de tour antihoraire et les deux miroirs nommés ; le menu Édition aussi.

- **Une opération neuve du moteur, et pas une suite de clics.** Le
  presse-papiers savait tourner un extrait ; il manquait de le reposer LÀ OÙ
  IL ÉTAIT, en une entrée de journal : lire, transformer en mémoire, vérifier
  que tout peut arriver, effacer la source, reposer, faire suivre les
  entités. Chaque passe après la première se branche par `echouer`, et les
  deux pannes possibles — la pose, puis les entités — sont provoquées
  (`MemorySource::tomber_en_panne`) : la source effacée revient, rien ne
  reste touché.
- **Le centre se prend en division TRONQUÉE.** Un quart de tour échange
  largeur et profondeur ; quand leur différence est impaire, le centre tombe
  entre deux blocs. Tronquer rend les gestes réversibles : quatre quarts de
  tour, ou un quart et son inverse, ramènent la boîte au bloc près — testé sur
  toutes les parités, de part et d'autre de zéro. Une division plancher la
  ferait glisser d'un bloc à chaque paire.
- **La sélection suit tout de suite**, comme au déplacement à la souris :
  une boîte prend la boîte d'arrivée, une forme libre voit chacune de ses
  cases passer par la MÊME formule que les blocs (`pivot::cases_apres`) — une
  seconde écriture finirait par envoyer la sélection d'un côté et les blocs
  de l'autre. Ctrl+J répété aligne donc une rangée.
- **Retourner et dupliquer lisent le REGARD**, pas une convention : l'axe
  horizontal le plus proche de là où l'on regarde décide du miroir et du pas.
  En plan, c'est le haut de l'IMAGE qui décide — nord en haut, Ctrl+M
  retourne nord-sud.
- **Un lasso tourne pour ce qu'il est.** Son dehors n'est ni effacé ni
  écrit. Avec l'air, l'air de la forme écrase son arrivée et le dehors voyage
  sous un marqueur que la pose saute — qu'aucun fichier ne reçoit, ni à
  l'effacement (on efface avec un VRAI `minecraft:air`), ni à la pose, et
  qui ne se compte pas parmi les états que la règle ignore. `copier-vers`
  accepte maintenant une forme : Ctrl+J sur un lasso pose le lasso, et
  n'emporte que les entités de ses cases.
- **Tout suit** : les états par les règles dérivées du pack (sans elles, les
  cases tournent et l'hôte dit que les orientations ne sont pas réécrites),
  les coffres avec leur case, les entités avec leur position, leur lacet et
  leur `UUID` — c'est la même entité, qui a tourné. Ce qui ne se reflète pas
  exactement, comme les membres d'un porte-armure, est ANNONCÉ.
- **Le journal dit le geste** : « Tourner sur place · rotation 90° »,
  « Retourner · miroir est-ouest », « Dupliquer la sélection » — jamais le
  nom de l'opération. Compter compte les DEUX passes, ce qu'efface la source
  et ce que pose l'arrivée, comme le `//move`.
- **Avec Coller ou Composant en main, Ctrl+R et Ctrl+M tournent la POSE**,
  pas le monde : c'est ce qu'on veut faire de ce qu'on tient. Un tirage ou
  une extrusion en cours retient les trois gestes, et le dit.
- **Cinquante-deux mutations, toutes tuées** — quarante-cinq d'abord, dont
  sept survivantes qui ont chacune demandé un test : effacer avec le
  marqueur du dehors, compter le marqueur parmi les intacts (au pivot comme
  à la copie), poser les entités au coin de DÉPART (invisible sur une boîte
  carrée, où les deux coins coïncident), oublier le compte de l'effacement,
  copier les entités de toute la boîte, perdre les entités approchées.
- **Pas d'aperçu du résultat avant le geste.** Il est immédiat et se défait
  d'un Ctrl+Z ; la sélection montre où il est allé.


### Le mètre : ce qui sépare deux cases, écrit dans la vue

```bash
cargo test -p tf-app --test gestes -- metre milieu decimale
cargo test -p tf-app --test outils -- metre mesure
cargo test -p tf-app --test etat -- metre
```

Le [*Ruler*](https://axiomdocs.moulberry.com/tools/utility/ruler.html)
d'Axiom, le mètre de SketchUp — l'outil **Mètre** (J) de la Conception :

| Geste | Effet |
|---|---|
| gauche | le premier point ; puis le second se FIGE ; un troisième recommence |
| droit, Échap | la mesure s'efface |
| changer d'outil | une mesure figée RESTE, celle qui suivait la souris part |

- **En blocs, BORNES COMPRISES** — ce que `//size` annonce. Un mur de
  x = 0 à x = 9 fait dix blocs : un mètre qui ne compterait pas le premier
  ferait bâtir chaque mur un bloc trop court. La distance de CENTRE à centre
  est là aussi (« 10 blocs est-ouest · 9 d'un centre à l'autre »), et en
  diagonale la boîte et la distance (« 4 × 1 × 5 blocs · diagonale 5 ») —
  au dixième, à la française, sans « ,0 » quand elle tombe juste.
- **Elle s'écrit DANS la vue**, au milieu de son trait. L'état relève le
  repère à chaque image AVEC la caméra (`Etat::repere_metre`, par
  `Camera::projeter`), donc l'interface n'en fabrique pas : derrière l'œil
  ou hors champ, pas d'étiquette. La souris sur l'inspecteur, le repère suit
  quand même — on vole, l'étiquette reste sur le trait.
- **Le trait prend la couleur de son axe** quand il n'en suit qu'un — rouge
  x, vert y, bleu z, les inférences de SketchUp —, blanc sinon ; pâle tant
  que son second point suit la souris. L'étiquette est cerclée de la même
  couleur, prise dans la même table (`scene::COULEURS_D_AXE`).
- **Le second point suit la visée de chaque image** par `relever_vise`, le
  chemin même de la fenêtre et de la capture : il n'y a pas de seconde
  visée à tenir juste.
- **Le ciel ne se mesure pas** : un clic sans rien sous le curseur ne pose
  ni ne fige rien, et le dit. Le plan de référence, lui, se mesure — c'est
  ce qui rend le mètre utile dans un monde vide.
- **Pur et sans moteur.** La mesure est un type de `gestes.rs`, l'outil ne
  demande rien au fil moteur, n'écrit rien et ne journalise rien. L'écart se
  calcule en `i64` : aux deux bouts du domaine, il ne tient pas en `i32`, et
  le profil de test le vérifie.
- **Vingt-quatre mutations, toutes tuées.**

### La forme posée au clic : sur la face, ou dans la matière

```bash
cargo test -p tf-app --test gestes -- forme sphere cylindre pyramide pointe symetrique coque dome tore liees base
cargo test -p tf-app --test outils -- forme apercu cone
cargo test -p tf-app --test moteur -- une_forme
cargo run --release -p tf-app --example forme
cargo run --release -p tf-app -- ../titisite/public/codex --capture forme.png --forme "dome 21" --curseur 720,250
```

Le [*Shape*](https://axiomdocs.moulberry.com/tools/drawing/shape.html)
d'Axiom — l'outil **Forme** (F) de la Conception :

| Geste, réglage | Effet |
|---|---|
| gauche | POSE la forme du bloc en main, assise sur la face visée |
| droit | la CREUSE dans la matière, sa base à la surface |
| forme | sphère, dôme, cube, cylindre, cône, pyramide, tore |
| taille | liée (un nombre, les proportions de la forme) ou séparée (largeur, hauteur, profondeur), de 1 à 256 |
| creux | 0 : pleine ; sinon l'épaisseur de la coque, ouverte sur sa base ou non |
| garder ce qui est bâti | n'écrit que dans l'AIR (*Keep Existing*) |
| pivot | sur la face, ou centrée sur le bloc visé |

- **Une case est de la forme quand son CENTRE y est** — la convention de
  `//sphere`. Écrite en coordonnées normalisées, `(2c + 1 − s) / s`, elle
  vaut pour toute taille, PAIRE comprise : une tour de huit est une tour de
  huit, pas de sept ou neuf. Une sphère de taille impaire est croisée case
  par case à celle du MOTEUR, pleine et creuse — aucune case n'est sur la
  frontière (Σd² entier contre (r + ½)², qui ne l'est pas), donc l'égalité
  est exacte —, et chaque étage d'un cylindre au disque du moteur.
- **Toute forme est symétrique à l'ulp près**, parce qu'une case et sa
  symétrique donnent deux opposés exacts. Une forme qui pencherait d'un
  cheveu se verrait sur un dôme de cent blocs, jamais dans un compte.
- **Une pointe ne disparaît jamais.** L'étage d'une pyramide prend son
  rayon à son BAS et garde toujours sa case centrale (quatre en largeur
  paire) : neuf de large et cinq de haut montent en 81, 49, 25, 9, 1 — une
  marche par côté et par étage, la pente d'un escalier — et aucun étage
  n'est vide ni ne déborde de celui du dessous, pour toute largeur et toute
  hauteur de 1 à 18.
- **La coque est la forme MOINS elle-même** posée dans la boîte rétrécie
  du creux : épaisseur constante, plancher et plafond compris. Ouverte, la
  boîte intérieure descend jusqu'à la base — un dôme sans plancher, une tour
  sans fond. Premier jet faux, attrapé par le test : l'intérieur d'un CUBE
  ou d'un cylindre débordait de sa propre boîte, puisqu'ils ne lisent pas
  toutes les coordonnées — 488 cases au lieu de 784 pour un cube creux de
  dix.
- **Sur la face, la HAUTEUR suit la normale** (`axes_de_forme`) : sous un
  plafond la forme pend (un cône devient une stalactite), contre un mur
  elle en sort (une pyramide est une pique, un dôme une abside), et la
  largeur reste horizontale tant qu'elle le peut. CREUSER part de la case
  visée et entre dans la matière : un dôme creusé est une cuvette, un cône
  un entonnoir. Centrée, la forme reste debout sur le bloc visé.
- **L'opération reçoit les CASES** (`Forme::Cases`) et leurs bornes : elle
  ne paie que la forme, jamais sa boîte, et le journal dit le geste —
  « Poser une sphère », « Creuser un cône » (`Commande::Geste`, que le Texte
  reprendra). Croisé par le FIL : ce que l'état envoie écrit ses cases et
  rien d'autre de sa boîte, creuser les vide, deux Ctrl+Z rendent le monde.
- **Les cases se jugent dans le FIL MOTEUR**, pas au clic : l'état décide
  OÙ — la boîte, le sens — et envoie la forme (`moteur::Trace`), le fil
  juge chaque case. Mesuré (`--example forme`, médiane de trois) : 0,01 ms
  pour une sphère de 9, 9 ms pour 128, **69 ms pour 256, 80 creuse** —
  cinq images figées si l'interface s'en chargeait, et l'interface n'attend
  jamais. Une forme qui ne tient pas dans sa boîte revient en échec sous le
  nom de son geste, et rien n'entre au journal.
- **L'aperçu est analytique** : les trois grands cercles d'une sphère, la
  base et les arêtes d'un cône ou d'une pyramide, les quatre cercles d'un
  tore — une centaine de segments par image QUELLE QUE SOIT la taille ; les
  cases ne se jugent qu'au clic, dans le fil. Ambre ce que le gauche posera, rouge
  léger ce que le droit creusera. Il se couche par la même règle que les
  cases, et un test croise les deux : chaque case posée tombe dans
  l'aperçu, pour chaque forme et chaque face.
- **Trente-neuf mutations, toutes tuées** — dont deux après coup : un
  cône CARRÉ et le rayon d'un étage pris en son MILIEU passaient tous les
  tests, parce qu'aucun ne regardait la base d'une forme plus large que deux
  fois sa hauteur — là où l'anneau extérieur se perd.
  `la_base_d_un_cone_ou_d_une_pyramide_est_entiere` la compte, pour toute
  largeur et toute hauteur de 1 à 20.

### La bibliothèque de plans : un dossier, et rien d'autre

```bash
cargo test -p tf-app --test bibliotheque
cargo test -p tf-app --test moteur -- ranger
cargo test -p tf-app --test interface -- bibliotheque
cargo run --release -p tf-app -- ../titisite/public/codex --capture plans.png --plans
cargo run --release -p tf-app -- ../titisite/public/codex --capture ranger.png --importer porte.schem --ranger "tours/porte"
```

Les [*Blueprints*](https://axiomdocs.moulberry.com/editor/windows/blueprints.html)
d'Axiom — la section **Bibliothèque** de l'inspecteur (la capture lit la
bibliothèque de l'application, ou le dossier que désigne `TITIFORGE_PLANS`) :

| Geste | Effet |
|---|---|
| **Ctrl+P** (ou *Édition › Ranger dans la bibliothèque…*) | le rangement s'ouvre sur le presse-papiers, sous le nom du fichier d'où il vient — « plan » pour une sélection copiée —, la section se déplie et le champ prend la main |
| un nom, puis **Entrée** | le presse-papiers part en `.schem` (Sponge v3) ; « tours/donjon » le range dans un sous-dossier, qui naît s'il manque |
| **Échap** | referme le rangement — avant tout autre geste |
| chercher | CHAQUE mot doit se trouver dans le chemin, dossier compris, sans casse ni accent : « eglise » trouve `Églises/cathédrale` |
| un clic sur un plan | le plan part au presse-papiers, l'outil Coller vient en main — le chemin d'un import, rien de plus |
| relire, et le bouton du dossier | relit le dossier ; l'ouvre dans l'explorateur, créé s'il n'existe pas encore |

- **Le DOSSIER est la vérité**, et il n'y a pas d'index à côté : un index se
  désaccorde du dossier au premier fichier copié à la main, et c'est le
  geste qu'on attend de quelqu'un qui se fait une bibliothèque. `plans/` vit
  à côté des séances et des plantages ; `TITIFORGE_PLANS` le déplace, et une
  variable VIDE vaut absente, comme pour les séances. Une bibliothèque qui
  n'a jamais servi n'existe pas encore : c'est une liste vide, pas une
  erreur.
- **La liste montre ce qu'un outil sait relire** — `.schem`, `.litematic`,
  `.nbt`, et le `.schematic` d'avant 1.13, que la lecture refusera en le
  NOMMANT plutôt qu'un fichier tu —, reconnu à l'extension pour la LISTE
  seulement : c'est l'import qui décide, par les octets. Rien de caché (un
  nom qui commence par un point), ni le temporaire qu'une écriture en cours
  laisse à côté de son nom. L'ordre est celui du chemin sans la casse, puis
  du chemin exact : TOTAL, jamais celui du disque.
- **Les plafonds se DISENT** : au-delà de 2 000 plans ou de huit niveaux de
  dossiers, la liste se tronque et l'écrit. Un lien vers un dossier ne se
  descend pas — un lien vers la racine ferait une boucle —, un lien vers un
  fichier se montre sous son propre nom, avec le poids de sa cible.
- **Un nom range sans jamais sortir de la bibliothèque.** Chaque morceau
  passe par `nom_de_fichier` — ce que Windows refuse devient « _ », `CON`
  devient `_CON`, accents et hangeul restent ; « .. » est refusé, et un nom
  qui commence par un point aussi : il serait rangé pour disparaître de la
  liste. L'extension tapée ne se double pas, sans couper un caractère en
  deux (« aéschem » se lit sans paniquer). Un nom refusé garde le rangement
  OUVERT et dit pourquoi — sinon le nom tapé partirait avec l'erreur.
- **Ce qui part est le presse-papiers tel qu'il est** — tourné, retourné,
  importé —, pas la sélection : c'est ce qu'Axiom range, et ce que le
  contour d'arrivée vient de montrer. Sa version est celle du
  PRESSE-PAPIERS (ses octets ont la forme de sa version), puis celle du
  monde. Par le FIL : vide, il ne range rien et le dit ; plein, le `.schem`
  se relit en Sponge v3, n'en écrase jamais un autre (« donjon (2) »), et se
  recolle en ce qui s'est copié ; ni le journal ni la séance n'en gardent
  trace — le monde n'a pas changé.
- **Pas encore** : les vignettes, les auteurs et les étiquettes d'Axiom ;
  et un plan rangé depuis un lasso porte l'air de sa boîte, comme un export
  — Sponge n'a pas de case « ne pas toucher ». Une vignette se recalcule :
  elle ira dans un cache qu'on peut effacer, jamais dans un index.
- **Quarante-deux mutations, toutes tuées** — dont une qu'il a fallu
  relancer : son ancre se trouvait aussi dans l'export, qui écrit par le
  même `ecrire_sans_ecraser`.

### Le texte en blocs : une police, une face, et le sens de lecture

```bash
cargo test -p tf-app --test texte
cargo test -p tf-app --test moteur -- texte
cargo test -p tf-app --test interface -- texte
cargo test -p tf-app --test gestes -- texte
cargo run --release -p tf-app -- ../titisite/public/codex --capture texte.png --texte "Minefield" --curseur 720,250
```

Le [*Text*](https://axiomdocs.moulberry.com/tools/drawing/text.html)
d'Axiom — l'outil **Texte** (Y) de la Conception :

| Geste, réglage | Effet |
|---|---|
| gauche | ÉCRIT le texte du bloc en main sur la face visée, ses lettres sortant de la matière |
| droit | le GRAVE dans la matière, depuis la face visée |
| texte | une ou plusieurs lignes ; la DERNIÈRE repose sur la case du curseur |
| police | Pretendard (latin et hangeul), Pretendard demi-gras, Space Mono (chasse fixe) — celles que l'application embarque déjà |
| hauteur | la hauteur des CAPITALES, de 1 à 256 blocs : un « H » de 12 fait 12 blocs ; jambages et accents débordent |
| épaisseur | de 1 à 64 blocs |
| alignement | à gauche, centré, à droite : le curseur au début, au milieu ou à la fin de chaque ligne |
| lettres creuses | seules les cases du bord de chaque lettre |
| garder ce qui est bâti | n'écrit que dans l'AIR (*Keep Existing*) |

- **La police se rastérise par ses CONTOURS** (`ab_glyph`, déjà compilé
  pour egui) : chaque caractère à une position ENTIÈRE — un « e » est le
  même partout où il tombe —, chaque ligne sur une base entière ; une case
  est pleine quand la lettre en couvre la moitié. Un « H » fait EXACTEMENT
  sa hauteur, rangées −h à −1, dans les trois polices et de 8 à 100 blocs :
  c'est la promesse de la fiche, et un test la mesure au lieu de la
  supposer.
- **Un caractère que la police n'a pas est NOMMÉ** — « Space Mono n'a pas
  « 한옥 » — essayer une autre police » —, jamais rendu en rectangle vide :
  une lettre fausse qui a l'air d'une vraie. Pretendard a le hangeul.
- **Le sens de lecture se vérifie par la CAMÉRA, pas par une table.** Sur
  les six faces, en posant et en gravant, sous sept caps : la droite du
  texte doit aller vers la droite de l'écran et son haut vers le haut, à
  travers `Camera::projeter`. Sur un mur il se tient debout ; sur un sol il
  se couche le long du haut de l'image, ramené à un axe — donc loin de
  soi —, au plafond vers soi ; vu à l'horizontale, le haut de l'image ne
  dit plus rien et c'est le REGARD qui décide ; pile en diagonale, X
  l'emporte, toujours — sinon l'axe clignoterait. En plan, un sol se lit le
  nord en haut, comme l'écran.
- **Poser part de la case d'avant, graver de la case visée** : sur la même
  face, deux couches qui ne se chevauchent jamais. La droite est
  `haut × normale`, et le pied de la dernière ligne tombe sur la case du
  curseur.
- **Les cases se rangent dans le FIL MOTEUR**, comme pour l'outil Forme
  (`moteur::Trace::Texte`) : l'état envoie le raster PARTAGÉ (un `Arc`, rien
  de recopié) et le placement ; le fil range les cases, rogne ce qui sort de
  la hauteur du monde, refuse ce qui sort du domaine des coordonnées. Le
  journal dit le geste — « Écrire « Minefield » », « Graver « Nostra… » ».
  Croisé par le fil, case par case : un texte écrit pose ses lettres et rien
  d'autre de sa boîte, sur ses deux couches d'épaisseur ; gravé, il les
  vide dans la matière ; deux Ctrl+Z rendent le monde ; hors du monde, il
  revient en échec sous le nom de son geste et rien n'entre au journal.
- **Le raster ne se refait que si le DESSIN change** (`texte::Memo`) :
  l'aperçu le relit à chaque image, et une frappe dans le champ ne doit pas
  payer soixante rastérisations par seconde. L'épaisseur et « garder » n'y
  sont pour rien, et une ERREUR se garde aussi. Un compteur le tient : cinq
  lectures, un raster.
- **L'aperçu est le BORD des lettres**, en arêtes fusionnées : ambre sur la
  face extérieure de ce que le gauche écrira, rouge léger sur la face visée
  pour ce que le droit gravera — et pas de rouge sur le plan de référence,
  où il n'y a rien à graver. Deux lettres qui se touchent par un COIN
  gardent deux traits qui se croisent : une ligne qui passerait de l'une à
  l'autre mentirait sur le dessin. Les coins bordent EXACTEMENT les cases
  sur les six faces — le long d'un axe négatif, le bord « gauche » d'une
  case est l'autre face de son cube. Au-delà de 8 192 arêtes, la boîte
  seule, et la fiche le dit.
- **Les plafonds se disent AVANT d'allouer** : 4 096 caractères, une boîte
  de raster de 2 048 × 2 048, 16 777 216 blocs posés — la taille de la plus
  grande forme de l'outil Forme.
- **La fiche dit ce qui partira avant le clic** — la taille du texte en
  blocs et le nombre de blocs posés, épaisseur comprise — ou ce qui
  l'empêche, dans les mots de la police. Taper dans son champ ne prend aucun
  outil : « f » et « y » sont des raccourcis partout ailleurs.
- **Cinquante-trois mutations, cinquante et une tuées ; les deux autres
  sont ÉQUIVALENTES, et c'est mesuré.** Retirer le crénage ne change rien :
  nos trois polices rendent un crénage NUL à `ab_glyph` — Pretendard porte
  le sien en GPOS, qu'il ne lit pas, et Space Mono est à chasse fixe ;
  l'appel sert une police qui aurait une table `kern`. Et « plus de la
  moitié » au lieu d'« au moins la moitié » ne diffère qu'à une couverture
  d'EXACTEMENT ½. Le premier tour en a laissé trois qui ne l'étaient pas :
  l'alignement à droite décalé de deux blocs — les tests disaient « à
  gauche du curseur », pas « d'une ligne entière » —, le seuil ramené au
  quart — aucun test ne regardait la LARGEUR d'un trait —, puis, au second
  tour, le centrage arrondi vers le haut, invisible tant que toutes les
  lignes testées avaient une largeur PAIRE. L'alignement se vérifie
  maintenant à la case près, sur les deux parités ; le seuil, sur des
  BARRES droites relevées dans les fichiers — le « I » des deux Pretendard,
  le « | » de Space Mono : une barre de w blocs couvre ⌊w⌋ ou ⌈w⌉ colonnes,
  sur cent dix-sept hauteurs, sans que le test recalcule une couverture.
- **Pas encore** : une police du disque (un `.ttf` choisi — le
  *Use Builtin Font* éteint d'Axiom), les dalles et escaliers qui lissent
  les bords chez Axiom — que son *Use Full Blocks* retire : nos lettres
  sont toujours en blocs pleins —, et une rotation libre du texte sur sa
  face (Ctrl+R tourne déjà la sélection).


### Le chemin : des nœuds, une courbe, un rayon

```bash
cargo test -p tf-app --test chemin
cargo test -p tf-app --test outils -- chemin
cargo test -p tf-app --test moteur -- chemin
cargo test -p tf-app --test interface -- chemin
cargo test -p tf-app --test gestes -- chemin
cargo run --release -p tf-app --example chemin
cargo run --release -p tf-app -- ../titisite/public/codex --capture chemin.png --chemin "chainette 0,-10,0 40,-10,0 40,-10,40" --curseur 720,250
```

Le [*Path*](https://axiomdocs.moulberry.com/tools/drawing/path.html)
d'Axiom — l'outil **Chemin** (Ctrl+L) de la Conception :

| Geste, réglage | Effet |
|---|---|
| gauche | un NŒUD de plus : devant la face visée, ou DANS la matière pour creuser |
| droit | retire le dernier nœud |
| Entrée | pose le chemin en UNE opération — Échap l'abandonne, « Reprendre le dernier » rend ses nœuds |
| courbe | droite (case pour case), Catmull-Rom (par chaque nœud), Bézier (par ses bouts), chaînette (qui pend) |
| mou, en arche | ce que la chaînette a de longueur en plus de sa portée, jusqu'à 200 % — ou qu'elle se dresse |
| rayon | de 0 (un trait d'un bloc) à 16 |
| coupe | ronde (une capsule) ou à plat (un ruban : une ROUTE) |
| bouclé | referme la courbe sur son premier nœud |
| creuser | vide le chemin au lieu de le poser |
| garder ce qui est bâti | ne pose que dans l'AIR (*Keep Existing*) |

- **La Catmull-Rom est CENTRIPÈTE** (la pyramide de Barry et Goldman) :
  des trois paramétrisations, la seule qui ne fasse ni boucle ni pointe
  entre deux nœuds rapprochés. Croisée à une écriture INDÉPENDANTE — la
  forme d'Hermite à tangentes non uniformes de Yuksel, Schaefer et
  Keyser —, chaque échantillon à 1e-4 près d'une référence de 20 000
  points. Aux bouts, un voisin fantôme : le reflet du voisin réel.
  Aucune des quatre courbes ne dépend du SENS du tracé.
- **La chaînette pend de sa LONGUEUR**, pas d'une flèche dessinée : son
  paramètre se trouve par dichotomie, et elle est croisée à sa flèche
  analytique, résolue sur une autre variable. Ses bornes dépendent du
  réglage — à 20 % de mou, 13 653 blocs de portée au plus, et à 13 500
  une flèche de près de 4 000 blocs — et c'est À ce réglage qu'elles se
  testent.
- **Chaque nœud est atteint EXACTEMENT** : un morceau pose son dernier
  point par son nœud, jamais par `f(1)`, qu'un arrondi décale — mesuré
  sur un câble de 2 000 blocs de dénivelé. Et l'amincissement du trait ne
  retire jamais la case d'un nœud, même pris dans un coin d'escalier.
- **À plat est une ROUTE, pas une rampe** : un plan discret naïf, son
  épaisseur portée par l'axe dominant de sa normale, semi-ouverte —
  exactement UN bloc par colonne sur une pente douce, d'un tenant sur une
  raide. Un disque balayé empilait trois blocs par colonne sur une pente
  de ½. Un segment vertical n'a pas de direction où coucher le ruban :
  c'est un puits de disques.
- **Le tube se juge contre le segment ENTIER**, dans des boîtes d'un rayon
  de long qui débordent du rayon de tous côtés. Deux boîtes voisines se
  chevauchent : une case tombait dans trois, et s'insérait trois fois, une
  case à la fois. Elle n'appartient plus qu'au morceau où tombe sa
  PROJECTION, et une rangée en X part en un appel
  (`Ensemble::inserer_rangee`). Puis la coupe se calcule UNE fois par
  segment (`Coupe`), avec une boucle par genre de coupe : une sonde où les
  bouts du segment étaient des CONSTANTES du programme allait 3,4 fois
  plus vite que la vraie fonction, sur la même boucle — l'optimiseur y
  précalculait ce que la vraie fonction refaisait à chaque case, deux
  racines et une division pour la coupe à plat. Mêmes cases au bloc près,
  croisées au balayage case par case :

  | tube | cases | avant | après |
  |---|---:|---:|---:|
  | droite, 1 000 blocs, rayon 16, ronde | 874 441 | 249 ms | **40 ms** |
  | droite, 16 000 blocs, rayon 16, ronde — le plus lourd permis | 13 707 049 | 4 790 ms | **642 ms** |
  | droite, 16 000 blocs, rayon 16, à plat | 528 869 | 1 013 ms | **242 ms** |
  | Catmull-Rom, 64 nœuds, 4 000 blocs, rayon 16, ronde | 3 546 860 | 2 419 ms | **293 ms** |
  | chaînette, 8 nœuds, 1 000 blocs, rayon 16, ronde | 1 033 916 | 702 ms | **86 ms** |

  Médiane de trois. Les cases se rangent dans le FIL MOTEUR
  (`Trace::Chemin`) : l'interface n'attend jamais, même la demi-seconde
  du plus lourd.
- **L'aperçu ne paie qu'une polyligne** de 2 048 points au plus — le pas
  grandit avec la longueur, et une décimation garde les nœuds quand leurs
  seules coupes dépassent —, refaite seulement quand un nœud ou la fiche
  change (`Etat::courbe_du_chemin`, compté). La courbe file jusqu'au
  curseur, comme le prochain nœud, et chaque nœud posé a son contour :
  ambre pour poser, rouge pour creuser.
- **Les plafonds se disent AVANT d'allouer** : 64 nœuds, 16 384 blocs de
  long, 16 777 216 blocs posés. Avec les constantes du jour, le plus lourd
  des chemins permis fait quatorze millions de cases et n'atteint pas ce
  dernier plafond : il se PARAMÈTRE (`cases_plafonnees`) pour que ses deux
  refus se testent — l'estimation avant de balayer, le compte pendant.
- **En Édition, les nœuds en main DORMENT** : ils ne s'affichent pas,
  donc Entrée ne pose pas un chemin qu'on ne voit pas, et Retour arrière
  n'en retire rien. Revenu en Conception, ils sont là.
- **Quatre-vingt-deux mutations : soixante-dix-neuf tuées, deux
  ÉQUIVALENTES, une sur du code mort, retiré.** La première passe en a
  laissé onze. Neuf demandaient un test : la boucle de Bézier non
  refermée, le premier nœud recliqué qui changeait la tangente, le
  dernier point pris par `f(1)`, trois défauts de la décimation — un
  filet qu'aucun aperçu ne sollicite, désormais testé seul —,
  l'amincissement qui retirait un nœud, les alias de noms, et l'aperçu
  montré en Édition, ce qui a fait trouver qu'Entrée y posait un chemin
  invisible. Une visait la couture de deux échantillons qui ne se touchent
  pas : impossible au pas choisi, elle est devenue une assertion. La
  « chaînette tendue acceptée » est équivalente : à peine plus longue que
  sa corde, la chaînette a un paramètre immense et rend la droite — ce
  que rend aussi le refus, qui retombe sur la droite. Sur le nouveau tube,
  une sur onze survivait : l'appartenance ARRONDIE au lieu du plancher. Elle
  ne sort une case de sa boîte qu'au grand rayon et sous un angle précis ;
  deux segments TROUVÉS par le calcul, une case perdue chacun, la tuent
  maintenant. La fin de ligne de `ranger` est inatteignable — la boîte
  déborde de la coupe d'un bloc, aucune rangée ne la touche —, et gardée :
  une fonction juste ne doit pas dépendre de la marge de son appelant.
- **Pas encore** : déplacer un nœud posé à la souris (le *gizmo*
  d'Axiom), un bloc et un rayon PAR nœud, les escaliers et dalles qui
  lissent une pente (*Use Stairs and Slabs*), *Extend to Ground*, et les
  coupes carrée et en demi-cercle.

### Le dégradé : des blocs dans l'ordre, du départ à l'arrivée

```bash
cargo test -p tf-ops --test degrade
cargo test -p tf-app --test outils -- degrade graduations arrivee_tenue
cargo test -p tf-app --test gestes -- degrade
cargo bench -p tf-ops --bench etages -- "5_|9_"
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-60,0,31,-20,31" --degrade "1:deepslate,1:stone,1:diorite,1:calcite" "0,-60,0" "0,-20,0"
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-60,0,31,-20,31" --degrade "1:stone,1:andesite" "16,-40,16" "16,-20,16" --choix forme=sphere --choix passage=doux
cargo run --release -p tf-app -- ../titisite/public/codex --capture degrade.png --degrade "0,-10,0 40,-10,0" --curseur 720,250
```

Le [*Gradient Painter*](https://axiomdocs.moulberry.com/tools/painting/gradientpainter.html)
d'Axiom — l'opération « Dégradé » du catalogue, et l'outil **Dégradé**
(Ctrl+I, la lettre du pinceau) de la Conception :

| Geste, réglage | Effet |
|---|---|
| gauche | le DÉPART s'il manque ; sinon l'ARRIVÉE là où l'on presse, et un trait de pinceau qui peint depuis elle |
| droit, Échap | oublie les deux points |
| Ctrl + gauche | déplace le départ, sans peindre |
| Ctrl + droit | pose l'arrivée et la TIENT : les traits suivants ne la déplacent plus |
| Appliquer à la sélection | le dégradé sur toute la sélection, forme libre comprise, sans pinceau |
| blocs | dans l'ORDRE, chacun avec sa largeur — des flèches pour réordonner (`Saisie::Bandes`) |
| forme | plan (le long du trait) ou sphère (le trait est un rayon) |
| passage | net, linéaire, doux (en S — le *Bezier* d'Axiom) |
| au-delà des bouts | prolonger le premier et le dernier bloc, ou rien (*Clamp to edge*) |
| peint | ce qui est bâti — l'air reste de l'air —, ou tout |

- **Un bloc est une BANDE, et sa largeur est son poids.** Le premier est
  pur jusqu'au centre de sa bande, le dernier depuis le centre de la
  sienne ; entre deux centres, le passage. « Net » coupe au BORD de
  chaque bande. À poids égaux, chaque bloc couvre sa part — mesuré.
- **Arithmétique ENTIÈRE, exacte.** Les positions sont en demi-unités,
  pour que centres et bords tombent sur des entiers ; en plan la
  projection tient dans un `i64`, en sphère `r²` se calcule sur 128 bits
  — sur 64, les coordonnées extrêmes d'un `i32` débordaient, trouvé à la
  relecture et tenu par un test aux plafonds. Le tramage linéaire en plan
  se décide SANS division ; la fraction de la sphère est une racine
  entière. Ce que l'arithmétique ne tiendrait pas se REFUSE et se nomme :
  un axe de plus de 65 536 blocs, plus de 256 bandes, des largeurs
  au-delà de 65 535, deux fois la même case.
- **Le tramage se hache sur la POSITION**, avec un sel figé : rejouable,
  indépendant de l'ordre de parcours, et il ne recopie pas le motif d'un
  mélange de la même graine.
- **Une seule lecture des paramètres** (`catalogue::degrade_de`) pour
  l'opération, l'aperçu et la fiche : l'aperçu ne peut pas graduer un
  autre dégradé que celui qui part, et la fiche refuse avec les mots du
  moteur, AVANT le trait. Les graduations de la vue sont croisées au choix
  du moteur : chaque plan gradué passe entre le centre de la dernière case
  d'un bloc et celui de la première du suivant.
- **Un dégradé dépend de la position, donc toujours l'étage bloc** — par
  le même chemin rapide que le mélange (`Tireur`, monomorphisé), croisé
  au chemin lent case pour case. Région pleine, A/B alterné contre le
  commit d'avant, médiane de 3 :

  | étage bloc, région pleine | avant | après |
  |---|---:|---:|
  | mélange, inchangé | 1 120 ms | 1 189 ms |
  | dégradé, plan, linéaire | — | 1 191 ms |
  | dégradé, sphère, doux | — | 3 135 ms |

  Le mélange bouge de 6 %, sous le seuil, pendant que les deux côtés
  dérivent de 9 % sur la séance. Le plan coûte un mélange. La sphère paie,
  dans ses zones de passage, une division et une racine sur 128 bits :
  × 2,6. Ce sera la cible si un usage la réclame — un trait de pinceau en
  touche quelques milliers, pas cent millions.
- **Trente-neuf mutations, trente-neuf tuées**, après avoir RETIRÉ ce
  qu'elles montraient inutile : des serrages de position (une position
  hors bornes passe déjà le premier ou le dernier seuil), un `n == 1 ||`,
  un `.min(u32::MAX)` et un `saturating_sub` que les invariants rendaient
  morts. Restent, sans test, des mutants presque équivalents : `<` contre
  `<=` au premier seuil, `g + 1` contre `g` — un écart d'une chance sur
  2³².
- **Pas encore** : un aperçu des BLOCS eux-mêmes — la vue gradue, elle ne
  peint pas. Les blocs se choisissent par leur couleur avec l'assistant de
  dégradé (plus bas).
- **Les passages gardent les PARTS, à largeurs inégales aussi.** D'abord
  écrits d'un centre de bande à l'autre, ils faisaient de « 1 de mousse
  pour 9 de pierre » 30 % de mousse au lieu de 10 : le passage mordait
  sur la bande étroite autant que sur la large. Aucun test ne le voyait —
  tous étaient à largeurs ÉGALES, où les deux écritures coïncident. Le
  passage est maintenant centré sur le BORD, sur la moitié de la bande la
  plus étroite des deux : chaque bloc garde sa part (1 % près, mesuré sur
  `[1, 9]` et `[1, 3, 2]`, pour les trois passages), et à largeurs égales
  rien n'a bougé — les anciens tests passent tels quels. Le coût non plus :
  A/B alterné contre le commit d'avant, médiane de trois — mélange
  1 210 → 1 333 ms, dégradé plan linéaire 1 416 → 1 290, sphère douce
  3 523 → 2 971 ; tout reste sous les 25 %, donc rien à annoncer.

### Le bruit : des blocs tirés par un champ, chacun sa part

```bash
cargo test -p tf-ops --test bruit
cargo test -p tf-ops --lib bruit
cargo test -p tf-app --test outils -- bruit
cargo test -p tf-app --test gestes -- bruit
cargo bench -p tf-ops --bench etages -- bruit
cargo run --release -p tf-ops --example couts_bruit
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-60,0,63,-20,63" --bruit "4:stone,3:andesite,2:cobblestone,1:mossy_cobblestone"
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-60,0,63,-20,63" --bruit "3:stone,1:diorite" --choix genre=cellules --choix passage=doux --entier echelle=12
cargo run --release -p tf-app -- ../titisite/public/codex --capture bruit.png --bruit "cellules doux 12" --curseur 720,250
```

Le [*Noise Painter*](https://axiomdocs.moulberry.com/tools/painting/noisepainter.html)
d'Axiom — l'opération « Bruit » du catalogue (`//noise`), et l'outil
**Bruit** (Ctrl+B, B seul restant la baguette) de la Conception :

| Geste, réglage | Effet |
|---|---|
| gauche | un trait de pinceau qui peint le bruit sur ce qui est bâti — UNE opération |
| droit | le motif SUIVANT : même champ, mêmes parts, un autre dessin — sans toucher à la graine du projet |
| Appliquer à la sélection | le bruit sur toute la sélection, forme libre comprise, sans pinceau |
| blocs | dans l'ORDRE, du creux à la crête du champ, chacun avec sa largeur — sa PART des cases |
| genre | perlin (doux, continu), veines (\|perlin\|, des filons), cellules (Worley), fissures (les bords de cellules), blanc (une valeur par case du réseau) |
| échelle, étirement | la taille d'un motif en blocs ; le rapport vertical — 0 rend un champ en COLONNES, 100 isotrope |
| octaves, finesse, force | des couches de détail ; la finesse (*lacunarity*) et la force (*gain*) ne s'affichent qu'au-delà d'une octave |
| désordre | les germes des cellules sur une grille (0) ou n'importe où dans leur case (100) — *jitter* ; affiché seulement pour les genres à germes |
| motif n° | 0 à 9 999 : un autre tirage du même champ — le 0 est le champ d'avant que le numéro existe |
| passage, peint | net, linéaire ou doux, comme le dégradé ; le bâti seul, ou tout |

- **Chaque bloc a SA PART des cases, quel que soit le champ.** Un perlin
  n'est pas uniforme — sa valeur se tasse autour de zéro — donc « un
  quart de terre » par seuils fixes en donnerait 10 % ici, 40 % là. Le
  champ est ÉGALISÉ par sa répartition MESURÉE (32 768 cases, 1 025
  quantiles), puis découpé en bandes comme un dégradé : la même rampe, le
  même tramage, le même `indice_le_long`. Mesuré sur chaque genre, à 2 %
  près.
- **Un plateau se répartit par hachage.** Perlin à l'échelle 1 ne prend
  que 17 valeurs, un bruit blanc une valeur par case du réseau : des cases
  ÉGALES. Sans départage, un plateau qui chevauche un seuil tombait tout
  entier d'un côté. Il s'étale sur son rang par un hachage de la position,
  à sel figé — rejouable, et les parts tiennent aussi là.
- **Le rang se lit par un index EXACT.** La dichotomie dans 1 025
  quantiles est une chaîne de chargements dépendants : 24 ns par case,
  plus que le champ lui-même. 4 096 seaux sur l'étendue des quantiles
  disent d'où partir, puis deux marches locales rendent EXACTEMENT ce que
  rend `partition_point` — croisé sur six répartitions (uniforme, cubique,
  à plateaux, constante, un point isolé, des valeurs au ras des seaux),
  aux quantiles, entre eux, hors de l'étendue, aux infinis et sur `NaN`.
  Exact, il le resterait en partant de ZÉRO, cinq cents pas plus loin :
  l'exactitude ne voit pas un index faux, le nombre de pas si. Compté sur
  20 000 valeurs de chaque genre, à deux échelles : **0,17 à 0,32 pas en
  moyenne, 2 au pire** — le test exige moins d'un demi-pas et au plus 4.
  Mesuré (`couts_bruit`, meilleur de 7, ns par case, 64³) :

  | genre | champ | + rang | bloc | avant l'index |
  |---|---:|---:|---:|---:|
  | perlin | 41,9 | 54,4 | 65,6 | 82,8 |
  | veines | 40,6 | 56,0 | 66,2 | — |
  | cellules | 214 | 235 | 248 | 259 |
  | fissures | 217 | 237 | 262 | — |
  | blanc | 15,0 | 28,1 | 34,4 | 51,3 |

  Les cellules paient leurs 27 cases de réseau : 215 ns de champ, que
  l'index ne touche pas. Un saut exact des cellules trop lointaines (une
  marge sûre sur la distance) est le prochain cran — si un usage le
  réclame : un trait de pinceau en touche quelques milliers.
- **Un champ en f64, des sels FIGÉS.** Chaque octave a son sel, le motif
  le sien (`PAS_DE_VARIANTE`), le tramage et le départage les leurs ; une
  empreinte par genre — et une pour un motif numéroté — fige le tout au
  bit près. Changer un sel change le monde de chaque utilisateur qui
  rejoue son journal.
- **Une seule lecture des paramètres** (`catalogue::bruit_de`) pour
  l'opération, la fiche et l'APERÇU : une tranche de 64 × 64 vue d'en
  haut, centrée sur la sélection, assez large pour quatre motifs, une
  teinte par bloc et sa part en légende — croisée point pour point au
  tirage du moteur. Elle se garde sur deux étages : la répartition se
  remesure quand les paramètres changent, la tranche se refait quand la
  sélection ou la graine bouge (`Etat::calculs_du_bruit`, compté).
- **Toujours l'étage bloc**, par le chemin du mélange (`Tireur`,
  monomorphisé) — une région pleine de 6,3 M de cases, criterion, avant
  puis après l'index du rang : témoin (mélange) 72,5 → 86 ms, perlin
  644 → 540, perlin doux 650 → 505, perlin à trois octaves 1 055 → 914,
  cellules 1 640 → 1 578, blanc 378 → 267. Le témoin n'a pas changé
  d'une ligne et a bougé de 19 % : c'est l'amplitude du bruit de la
  machine ce jour-là. Seul le blanc passe les 25 % (− 29 %) ; le perlin
  s'en approche (− 16 à − 22 %), et `couts_bruit`, au meilleur de sept,
  le confirme mieux qu'une médiane de criterion (82,8 → 65,6 ns par
  case).
- **31 mutations, 31 tuées** — dont trois qui survivaient au premier
  passage et désignaient chacune une chose différente. Le dernier niveau
  de la rampe n'était atteint par aucune case tirée (une sur 32 768) : un
  test unitaire le donne. Un passage deux fois trop large ne se voyait pas
  à largeurs 1 et 3, où la demi-largeur entière vaut zéro : le profil se
  vérifie maintenant aux largeurs × 1, × 2 et × 5. Et le retour au motif 0
  était bien testé — par un test dont le NOM ne contenait pas « bruit »,
  donc que le filtre de la mutation n'exécutait pas.
- **Pas encore** : les *metaballs* et le *splatter* d'Axiom, ses SEUILS
  (une valeur de champ par bloc au lieu d'une part), les poids W1 / W2 /
  W3 de Worley, l'étirement par axe (on n'étire que la verticale), et
  ses deux courbes (répartition cumulée, densité).

### La symétrie : un nœud, des miroirs, et chaque geste sur ses images

```bash
cargo test -p tf-ops --test symetrie
cargo test -p tf-ops --test executer -- passes
cargo test -p tf-app --test symetrie
cargo test -p tf-app --test moteur -- symetrie
cargo test -p tf-app --test interface -- symetrie
cargo run --release -p tf-app -- ../titisite/public/codex --capture sym.png --symetrie "0.5,-10,0.5 x z" --forme "sphere 9" --curseur 720,250
```

Le [*Setup Symmetry*](https://axiomdocs.moulberry.com/builder/buildertools/setupsymmetry.html)
d'Axiom — l'outil **Symétrie** (Ctrl+E) de la Conception :

| Geste, réglage | Effet |
|---|---|
| gauche | pose le NŒUD sur la face visée — à son milieu, au milieu d'une arête ou sur un coin, selon l'endroit du clic — et allume la symétrie |
| droit | retire le nœud ; miroirs et rotation restent pour le prochain |
| Ctrl+M | les miroirs, à tour de rôle : est-ouest, nord-sud, les deux, aucun |
| Ctrl+R | la rotation : aucune, demi-tour, quart de tour — le quart est SAUTÉ, en le disant, quand le nœud est au milieu d'une arête |
| active | éteinte, elle garde son nœud, gris dans la vue au lieu de jaune |

- **Le groupe se calcule, il ne s'énumère pas.** Deux miroirs font le
  demi-tour ; un miroir et le quart de tour, les huit images du carré.
  `Symetrie::nouvelle` ferme le groupe depuis ses générateurs, et chaque
  image est une bijection des cases dont l'inverse est dans le groupe —
  vérifié sur des boîtes des deux côtés de l'origine.
- **Le nœud est en DEMI-blocs.** `2x + 1` tombe au milieu du bloc `x`, `2x`
  sur sa face ouest : c'est ce qui le pose sur une face, une arête ou un
  coin sans un seul flottant. Une réflexion envoie toujours une case sur une
  case ; le quart de tour, seulement si le nœud tombe, vu d'en haut, au
  milieu d'un bloc ou sur un coin. Au milieu d'une arête il est REFUSÉ et
  nommé : arrondir décalerait une image sur deux d'un bloc entier.
- **Les paramètres suivent selon ce qu'ils SONT.** Un point (le départ d'un
  dégradé) se réfléchit comme une case, un vecteur par sa seule partie
  linéaire, une direction se permute, une transformation se conjugue, un
  bloc à état passe par la règle du pack — `Oak_Stairs[facing=east]` tapé au
  clavier est normalisé PUIS réfléchi. D'où `Saisie::Point`, un genre de
  paramètre à part : confondu avec un vecteur, le dégradé d'une image
  partirait de l'autre côté de l'origine du monde. Ce que la règle ne sait
  pas réécrire reste tel quel et se COMPTE ; un bloc sans état ne lui
  demande rien.
- **Une passe par jeu de paramètres, une entrée de journal pour tout.**
  Peindre de la pierre en quatre exemplaires est UNE passe sur l'union des
  quatre formes ; poser un escalier en miroir en fait deux, parce que
  l'escalier réfléchi ne regarde pas du même côté. `executer_passes` les
  enchaîne sous un seul compte rendu (`CompteRendu::absorber`) — un Ctrl+Z
  les défait toutes —, et une passe qui échoue défait celles d'avant
  (`echouer`), vérifié par une panne provoquée à la seconde.
- **Seuls les GESTES se répètent.** Poser, casser, extruder, peindre,
  dégradé, bruit, sculpter, forme, texte, chemin : l'état enveloppe leur
  commande (`Etat::symetriser`) là où il la construit, et un réglage qui ne
  tient pas REFUSE le geste plutôt que de le poser seul — un geste sans ses
  images serait asymétrique en silence. « Appliquer à la sélection » ne se
  répète pas : c'est une opération sur une zone, pas un geste. Ni les
  éléments typés, dont le document ne sait pas ce qu'est un mur « en
  miroir », ni le collage. Deux décisions portent sur ce même fait — l'outil
  qui MONTRE ses images (`Outil::repete_en_symetrie`, que lisent la vue et
  la pastille) et la commande qui part ENVELOPPÉE — : elles sont croisées
  outil par outil. Chaque outil du rail fait son geste, symétrie allumée
  puis éteinte ; un outil qui montrerait des images sans les poser, ou les
  poserait sans les montrer, fait rougir le test, et un outil répété dont
  le test ne connaît pas le geste aussi.
- **L'aperçu montre ce que le moteur écrira.** Les images des aperçus —
  bloc visé, forme, texte, chemin, dégradé, trait en cours — sont DÉRIVÉES
  des coins du moteur (`Symetrie::coin`, puis `scene::image_affine`), jamais
  d'une seconde formule : l'image du contour du bloc visé est croisée au
  contour de la case que `Symetrie::case` désigne, pour les huit images, des
  deux côtés de l'origine. Au-delà de 200 000 segments, une image se réduit
  à la boîte de son aperçu.
- **66 mutations sur le moteur, toutes tuées** — dont cinq qui survivaient
  au premier tour : une clé sans état passée quand même à la règle, l'union
  des boîtes incomplète, des paramètres non normalisés, et le compte et la
  graine perdus d'une passe à l'autre. Ces deux dernières ne se voyaient sur
  aucun test : ils posaient de la pierre, qu'aucune graine ne tire, et ne
  lisaient pas le compte.
- **46 mutations sur la coque, toutes tuées** — dont deux qui survivaient
  au premier tour, et chacune avait trouvé un vrai trou. Le fil pouvait
  exécuter une SEULE fois un bloc posé en symétrie : les gestes tracés
  passent par un autre bras, et seul eux étaient vérifiés. Et le plafond
  d'aperçu pouvait compter l'original avec ses images, un exemplaire de
  trop : le seul test passait 200 001 segments, là où les deux comptes
  s'accordent. Il prend maintenant la frontière exacte, des deux côtés.
- **Écarts assumés avec Axiom.** Le miroir haut-bas, qu'Axiom offre sur les
  trois axes : aucune règle ne sait renverser un escalier (`half=top` est un
  autre état), donc refléter les cases sans les états poserait des marches à
  l'envers. Le nœud se pose au clic GAUCHE et se retire au droit — gauche et
  droit restent aux outils —, et il ne s'efface pas tout seul au-delà de
  256 blocs. Les miroirs sont à Ctrl+M, la touche du miroir de la sélection,
  et non Ctrl+F.

### Les vues enregistrées : des endroits nommés, en onglets

```bash
cargo test -p tf-app --test vues
cargo test -p tf-app --test interface -- onglet
cargo test -p tf-app --test outils -- ctrl_et_un_chiffre
cargo run --release -p tf-app -- ../titisite/public/codex --capture vues.png --vues "Tour nord;Pont*;Cour"
```

Les [*Saved Views*](https://axiomdocs.moulberry.com/editor/windows/views.html)
d'Axiom — des onglets au coin haut-gauche de la vue :

| Geste | Effet |
|---|---|
| Ctrl+T, ou « + » | enregistre une vue là où l'on est, sous le premier nom « Vue n » libre ; elle devient l'active |
| Ctrl+1 … 9, ou un clic sur l'onglet | va à la vue ; celle qu'on quitte RETIENT où l'on était |
| recliquer l'onglet actif | une vue épinglée ramène à son épingle ; une autre ne bouge pas |
| double-clic | renomme : l'onglet devient un champ, Entrée valide, Échap annule |
| clic droit | épingler (l'active : là où l'on est), désépingler, renommer, déplacer à gauche ou à droite, retirer |
| *Affichage* | « Nouvelle vue » et la liste des vues, l'active cochée |

- **Une vue retient ce dont l'IMAGE dépend**, et rien d'autre : le vol, le
  plan s'il est actif, le plan de référence et la coupe 3D. Une vue
  « Étage » en plan coupe donc à l'étage quel que soit le niveau pris
  entre-temps — la règle de Revit, où chaque vue a son plan de travail —,
  et le niveau actif suit quand un niveau porte cette hauteur. L'outil, la
  sélection, le bloc en main ne sont pas des propriétés d'un point de vue.
- **Le fichier vit À CÔTÉ des séances**, un par monde, sous la clé du
  dossier de séance (`<données>/titiforge/vues/<nom>-<empreinte>.txt`) :
  une séance sans travail en attente EFFACE son dossier en se fermant,
  donc après chaque « Écrire dans la save ». Un test ferme une telle séance
  et relit les vues.
- **Au bit près, ou pas du tout.** Les flottants s'écrivent par `Display`,
  le plus court texte qui se relit exactement ; une ligne `fin` ferme le
  fichier, donc une coupure ne se relit jamais — même au milieu d'un nom,
  où elle aurait donné une vue au nom raccourci (vérifié à chaque octet).
  Un fichier qui ne se relit pas part de côté (`….txt.illisible`) ; un
  fichier qu'on n'a pas pu OUVRIR reste où il est, et rien ne s'écrit
  par-dessus jusqu'à la fermeture. L'écriture passe par un voisin renommé :
  une coupure de courant laisse l'ancien fichier.
- **Ctrl+chiffre va aux vues** et ne tape jamais une longueur : pendant un
  tracé, Ctrl+2 change de point de vue et le tracé continue. Les chiffres
  se lisent par la touche PHYSIQUE, donc Ctrl+1 marche en AZERTY.
- **86 mutations, toutes tuées — dont cinq au second passage.** Préparer la
  liste a déjà fait combler sept trous avant de lancer quoi que ce soit :
  retirer l'onglet du MILIEU (qui distingue la voisine de gauche de celle
  de droite, ce que ni le premier ni le dernier ne font), et le moment où
  les vues doivent s'écrire — changer de vue oui, rester sur place non, un
  refus non, rouvrir un monde non. Puis cinq mutations ont SURVÉCU, et
  chacune désignait un test qui ne mesurait pas ce qu'il disait :
  - une écriture des positions à trois décimales se relisait au bit près :
    le flottant « difficile » de la fixture était `0.1 + 0.2`, qui vaut
    0,3 tout rond en f32 ;
  - refuser la borne HAUTE du plan de référence passait : la vue qui la
    portait la perdait en route — ajouter une vue fait retenir à l'active
    où l'on est. La fixture vérifie maintenant ce qu'elle porte ;
  - oublier d'écrire après un déplacement d'onglet passait : la vue créée
    juste avant avait déjà levé le drapeau ;
  - garder les vues d'avant sur un monde sans fichier passait : le test
    partait d'un état qui n'en avait qu'une ;
  - un Échap qui VALIDERAIT le renommage passait : le texte et Échap
    arrivaient dans la même image, et egui ôte le clavier au champ au début
    de l'image d'Échap — le champ n'avait jamais pris le texte.
  Commande : `python3 muter_wt.py mut_vues.json` sur un arbre de travail à
  part (la liste est engendrée et chaque `avant` vérifié présent une fois).
- **Écarts assumés avec Axiom.** Les vues ne retiennent pas la vitesse de
  vol, ni la sélection ; 20 vues au plus (la rangée d'onglets ne tiendrait
  plus) ; Ctrl+1 … 9 n'atteint que les neuf premières.

### L'assistant de dégradé : des blocs choisis par leur couleur

```bash
cargo test -p tf-assets --test couleur
cargo test -p tf-app --test gamme
cargo test -p tf-app --test interface -- l_assistant
cargo run --release -p tf-app --example gamme -- ../titisite/public/codex "10 deepslate calcite"
cargo run --release -p tf-app -- ../titisite/public/codex --capture gamme.png --taille 1400x900 --gamme "10 deepslate calcite" --degrade "0,-10,0 40,-10,0"
```

Le [*Gradient Helper*](https://axiomdocs.moulberry.com/builder/gradienthelper.html)
d'Axiom : une RANGÉE de cases sous la fiche du Dégradé et du Bruit. On
épingle deux blocs ou plus ; chaque case libre prend le bloc du pack dont la
couleur est la plus proche de celle qui l'attend entre ses voisines
épinglées.

| Geste | Effet |
|---|---|
| « Choisir par la couleur… » (fiche du peintre) | déplie l'assistant et l'amène à l'écran |
| clic sur une case | la choisit : son champ, ses boutons |
| clic droit sur une case libre, ou ◀ ▶ | le bloc suivant, le précédent, en bouclant |
| le champ de la case | un bloc tapé s'épingle en le quittant ; refusé, le champ reprend l'ancien et le message dit pourquoi |
| « Épingler », « Bloc en main », « Libérer », « Prendre » | figer ce qu'une case montre, y mettre le bloc en main, la rendre libre, mettre son bloc en main |
| « cases » | de 2 à 32 ; les épinglées gardent leur place RELATIVE |
| « Vers le dégradé », « Vers le bruit » | une bande par suite de cases au même bloc, aussi large que la suite |
| « Reprendre ses blocs » | la rangée repart des blocs du peintre, répartis du premier au dernier |
| « Vers la barre » | neuf blocs au plus, répartis du premier au dernier ; le premier en main |

- **La couleur d'un bloc se MESURE sur ce qu'on en voit**
  (`tf-assets/src/couleur.rs`) : la moyenne de ses faces visibles, chacune
  pesée par son AIRE — le côté d'une dalle pèse moitié — et par ce que sa
  texture COUVRE — une frange d'herbe qui couvre un quart de la face pèse un
  quart —, la teinte de biome sur les seules faces qui portent `tintindex`.
  En LINÉAIRE : un damier noir et blanc vu de loin est un gris linéaire de
  0,5, l'octet 188, pas la moyenne des octets (127,5). Une face sans aire ne
  compte pas, même texturée ; un bloc sans face visible n'a pas de couleur
  et n'est jamais proposé.
- **Trois drapeaux par bloc, les filtres d'Axiom** : *cube* (un cuboïde
  remplit la case — la règle même du catalogue), *opaque* (aucun trou au
  cube plein, ou aucun trou du tout pour un modèle), *une seule texture*.
  Par défaut cubes pleins ET opaques : 734 blocs sur 2 447 dans le pack du
  serveur.
- **La cible se mêle en OKLab**, l'espace d'Ottosson où un même écart se
  VOIT pareil partout : entre deux épinglées, une case reçoit le mélange au
  prorata de sa place. Le milieu du noir et du blanc y est le gris de
  clarté moitié, l'octet 99 — ni 128 (le milieu des octets) ni 188 (le
  milieu de la lumière). OKLab est croisé à une voie INDÉPENDANTE — la
  matrice sRGB → XYZ, puis les M1 et M2 d'Ottosson, ancrée à sa table
  d'exemples — partout à 2·10⁻³ près, et aux primaires de CSS Color 4 à
  2·10⁻⁵ près.
- **Le plus proche, puis le suivant** : les candidats se rangent par
  (écart, nom), un ordre TOTAL, donc deux couleurs égales ne s'échangent pas
  d'une image à l'autre. Le clic droit passe au rang suivant sans trier
  toute la liste (`select_nth_unstable_by`).
- **Une épinglée passe les filtres** — on l'a choisie — et guide quand
  même ; une épinglée dont le pack ne dit pas la couleur s'épingle, et le
  message dit qu'elle ne guidera rien.
- **Redimensionner ne perd ni ne mélange rien** : vérifié sur chaque
  rangée de 2 à 9 cases, chaque choix d'épinglées, vers 2 à 12 cases.
- **Gardée tant que rien ne change** (`Etat::gamme_resolue`, compté par
  `calculs_de_gamme`) : l'inspecteur la redessine à chaque image, elle ne
  se résout que si la rangée ou la table change.
- **Mesuré sur le pack du serveur** (`--example gamme`, médiane de 5) :
  2 447 couleurs en **7,5 ms**, une fois à l'ouverture du pack — 850 cubes
  pleins, 1 602 opaques, 1 855 d'une seule texture —, et une rangée de dix
  cases en **0,05 ms**. De `deepslate` à `calcite`, les huit cases libres
  prennent `storage_coal_ore`, `inlaid_stone_bricks_circle_empty`,
  `gravel`, `patterned_marble_bricks_5`, `smooth_stone`, `paper_block_1`,
  `diorite`, `white_marble_large_bricks` — chacun à moins de 0,013 de sa
  cible.
- **Une image d'egui peut se jouer DEUX fois, et la première passe est
  jetée.** « Choisir par la couleur… » amène l'assistant à l'écran. Prise
  une seule fois (`mem::take`), la demande l'envoyait 33 points AU-DESSUS
  du bord du panneau : mesuré, 31 passes pour 30 images — une grille neuve
  fait rejouer la première (`request_discard("new Grid")`), et dans la
  passe jetée l'assistant était 42 points plus bas. Le drapeau était
  consommé là, et la cible prise sur une mise en page que personne ne
  voit. La demande tient maintenant jusqu'à ce que le titre soit À
  L'ÉCRAN ; egui met la cible à jour sans relancer l'animation. La
  bibliothèque (Ctrl+P) prend sa demande de la même façon et ne l'a jamais
  montré : sous elle, il n'y a qu'une section repliée, et le défilement
  bute au bas du panneau.
- **Soixante-dix-sept mutations : soixante-seize tuées, la dernière
  équivalente — sa ligne est partie.** Préparer la liste a fait RETIRER trois
  lignes qui ne pouvaient pas se tromper : les serrages de la conversion en
  octet sRGB (`as` sature déjà — le test fige maintenant ±∞), le « à ras du
  bord » exigé du cuboïde qui remplit la case (il l'est par définition, sur
  ses six faces) et la garde du clic droit sur une épinglée dans l'interface
  (`Gamme::tourner` la refuse : c'est l'état qui décide). Puis trois ont
  survécu :
  - refuser 32 cases passait : le test refusait 1 et 40, et n'acceptait
    jamais la borne. Il prend maintenant les deux bornes et refuse 33 ;
  - « Reprendre ses blocs » qui remettrait les filtres par défaut passait :
    le test partait des filtres par défaut ;
  - tourner sans ramener le rang dans `0..n` passait, et avec raison :
    `(r mod n + p) mod n` vaut `(r + p) mod n`. La ligne est partie.
- **Clippy demandait `w <= 0.0` à la place de `!(w > 0.0)`, et ce n'est pas
  la même chose.** NaN est faux dans les deux comparaisons : l'ancienne forme
  écartait une face d'aire indéfinie SANS LE DIRE, la nouvelle l'aurait
  comptée — et une seule face NaN fait de la moyenne un NaN, donc d'un bloc
  une couleur qui ne se compare plus à rien. Le pack ne borne pas ses
  coordonnées (`triplet` lit un f64 et le serre en f32, 1e39 devient
  l'infini) : la garde dit maintenant `!w.is_finite()`, et un bloc
  « démesuré » la tient, une face NaN et une face infinie. Trois mutations
  de plus sur ces gardes, trois tuées.
- **Écarts assumés avec Axiom.** Pas de filtre *Solid* : le pack ne dit pas
  ce qui arrête un joueur. La teinte est celle des plaines, pas celle du
  biome où l'on bâtit. La rangée ne se dessine pas en blocs dans la vue :
  c'est le peintre qui pose.

### Les notes : un texte et sa flèche, posés sur une face

```bash
cargo test -p tf-app --test notes
cargo test -p tf-app --test interface -- note
cargo run --release -p tf-app --example notes [-- --pack <assets>]
cargo run --release -p tf-app -- ../titisite/public/codex --capture notes.png --taille 1400x900 --notes "0,-10,0 haut Entrée du donjon — porte en chêne;40,-10,0 haut Tour nord : à monter de 12 blocs;20,-10,40 haut Cour"
```

Les *notes de texte* de Revit, avec leur ligne de repère : l'outil **Note**
(Ctrl+N), dans le groupe *Annoter* avec le mètre.

| Geste | Effet |
|---|---|
| taper dans « Texte de la prochaine note » | le texte du prochain clic ; ce qui ne tient pas — une tabulation, plus de 80 caractères — se dit AVANT le clic |
| clic gauche sur une face | la note s'y pose : sa flèche au milieu de la face, son étiquette à côté, choisie |
| clic droit avec l'outil | les notes de la case visée s'en vont |
| glisser une étiquette | la place, de ce que la souris a parcouru |
| clic sur une étiquette | la choisit : son texte se change dans la fiche, validé en la quittant |
| clic droit sur une étiquette | « Modifier le texte », « Retirer » |
| *Affichage › Notes* | les cache toutes, ou les remontre |

- **Une note pointe une FACE, pas une case.** La case seule ne dit pas où
  poser la flèche ; la face visée, si : c'est ce qu'on regardait en
  cliquant. Elle se déduit de la case et de celle d'avant (`face_entre`),
  la paire même que la pose d'un bloc, donc rien ne se pose sur le plan de
  référence ni dans le ciel.
- **Le décalage est en POINTS d'écran, pas en blocs.** Une étiquette à trois
  blocs de sa pointe se collerait à elle de loin et sortirait de l'écran de
  près ; celle de Revit reste à sa place sur la FEUILLE. Il désigne le
  CENTRE de l'étiquette — elle passe d'un côté à l'autre de sa pointe sans
  qu'aucun bord ne la désigne —, borné à ±400 points, et l'étiquette ne
  sort jamais de la vue.
- **Ce qui la cache se lit par la règle de la visée.** Le rayon du pixel de
  la pointe — celui de `Camera::rayon`, donc juste en plan et en élévation
  — s'arrête-t-il AVANT elle ? Une marge d'un centième de bloc : la pointe
  est SUR la frontière de sa case, et un bloc posé devant la face se
  traverse sur au moins un demi-bloc. Croisé à un témoin qui échantillonne
  le segment de l'œil à la pointe au cent-millième. La coupe ôte ce qu'elle
  ôte : un bloc qu'elle retire ne cache rien, un bloc qu'elle tranche cache
  par son bas, comme la visée le vise. En plan, la portée est toute la
  profondeur que le plan montre ; en vol, celle de la visée — au-delà, on ne
  sait pas, et on ne l'affirme pas.
- **Ce que ça coûte se COMPTE.** Une note hors de l'image ne lit aucune case,
  une note cachée s'arrête au premier bloc, des notes masquées ne lisent
  rien. Le pire cas est borné par le plafond du monde : deux cents notes,
  chacune à la portée entière. Mesuré sur la fixture de BUILD
  (`--example notes`, médiane de cinq) :

  | Scène | par image | notes vues | cachées | cases lues |
  |---|---:|---:|---:|---:|
  | trente notes sur une façade, de près | **0,037 ms** | 30 | 0 | 1 605 |
  | deux cents DANS le bâtiment, vu de dehors | **0,23 ms** | 196 | 196 | 13 232 |
  | deux cents à la portée entière, ciel dégagé | **1,1 ms** | 196 | 0 | 71 506 |

  Le dernier valait **4,2 ms** tant que la visée consultait la table de
  hachage de la grille à CHAQUE case. Elle lit maintenant par le lecteur à
  mémoire d'UNE section, comme le lasso (`Monde::solide`) : mêmes cases
  lues, × 3,7. La façade passe de 0,086 à 0,037 ms.
- **Une adresse de section se calcule à UN endroit** (`adresse_de`,
  `tf-mesh`). Il y en avait trois copies, deux gardées contre ce qu'un `i8`
  ne tient pas et une non : la grille — donc la visée et la pipette —
  relisait un mur 4 096 blocs plus haut, la case y = 4 100 tombant dans la
  section de y = 4. Personne ne vole si haut, et c'est pour ça que rien ne
  l'avait montré ; trouvé en branchant la visée sur le lecteur à mémoire,
  pour une raison de vitesse.
- **Trois copies de la même règle, devenues une.** La visée, le lasso et
  l'occultation écrivaient chacun « pleine ET laissée par la coupe » dans leur
  propre fermeture — trois copies qui n'avaient pas encore divergé.
  `rencontre` et `portee_de` (`etat.rs`) sont maintenant la seule écriture.
- **Le fichier par monde est devenu un module.** Les vues avaient leurs
  règles — à côté des séances, écrit d'un coup, relu au moindre doute en
  `None`, mis de côté s'il ne se relit pas, jamais écrasé s'il n'a pas pu se
  LIRE ; les notes avaient besoin des mêmes, mot pour mot.
  `fichier_de_monde.rs` les tient pour les deux, qui n'apportent que leur
  décodeur.
- **`trim` ôte U+0085.** NEL est à la fois un blanc et un caractère de
  contrôle : en bord de texte il disparaît sans bruit, au milieu il est
  refusé. Le premier test le croyait refusé partout ; c'est le test qui
  avait tort, et il dit maintenant les deux.
- **Mutations : 79, toutes tuées** — 71 sur les notes, 8 sur la règle
  d'adresse et la mémoire de la visée. Quatre survivaient au premier
  passage, et chacune désignait un trou du test, pas du code :
  « choisir » ne repassait pas en Conception quand la Note y était restée
  l'outil — aucun test ne partait de l'Édition avec la Note encore en main ;
  « reprendre » ne vidait plus ce qui attendait d'être écrit — la coque
  l'écrit toujours avant, donc seul un test de l'ÉTAT, sans la coque,
  pouvait le voir, et c'est ce qui garde de récrire un fichier qu'on n'a
  pas pu lire ; une étiquette pouvait naître sous l'inspecteur — aucune
  note du test n'y tombait ; et une case hors adresse lue comme
  l'identifiant 0 au lieu d'`ABSENT` passait, parce que sur la fixture de
  BÂTI l'état 0 de la table est justement de l'air. Le test d'enroulement
  tourne maintenant aussi sur le terrain, où l'état 0 est la roche du fond
  — comme sur une vraie save.
- **Écarts assumés avec Revit.** Une note tient sur UNE ligne : le fichier
  en prend une par note, et une étiquette de quatre lignes dans une vue de
  vol masquerait ce qu'elle annote. Elle pointe une face, jamais un point
  libre dans l'air. Elle n'a ni taille ni style : ce sont des notes de
  travail, pas un plan à imprimer.

### Le navigateur de projet : ce que le monde porte, et un clic qui y mène

```bash
cargo test -p tf-app --test navigateur
cargo test -p tf-app --test interface -- navigateur
cargo test -p tf-render --test controles -- cadrage
cargo run --release -p tf-app -- ../titisite/public/codex --capture projet.png --taille 1400x900 --monde D:\monde-essai --niveaux "Sol:64*;Étage:70;Combles:76" --vues "Cour;Tour nord*" --projet
```

Le *Project Browser* de Revit : la section « Projet » de l'inspecteur, sous
l'historique, repliée d'abord — *Affichage › Navigateur de projet* la déplie
et fait défiler l'inspecteur jusqu'à elle.

| Rubrique | Une ligne dit | Un clic |
|---|---|---|
| Niveaux | le nom, `y = …` | ouvre son plan, comme F5 |
| Vues | le nom, « épinglée » | y ramène, comme son onglet |
| Murs, Dalles, Ouvertures, Toits | un type et son compte ; sous lui, ses éléments, leur taille et leur lieu | passe le type en main avec son outil ; un élément se MONTRE |
| Composants | une définition, sa taille, ses instances ; sous elle, chaque instance | passe le composant en main ; une instance se montre |
| Notes | le texte, la case et la face | choisit la note et la montre de son côté |

- **L'arbre se décide dans l'état** (`navigateur.rs`, pur) : l'interface
  dessine `Etat::navigateur` et rend le clic à `Etat::aller_a`, qui passe
  par les chemins qui existaient — `activer_niveau`, `basculer_plan`,
  `aller_a_la_vue`, `agir(Action::Outil)`, `choisir_type`, `choisir_note`.
  Jamais une copie : un niveau ouvert depuis l'arbre est le plan que F5
  aurait ouvert, et le test le compare à F5.
- **Une ligne est « courante » quand elle est EN SERVICE**, pas quand on
  vient de la cliquer : le niveau dont le plan est allumé, la vue active,
  le type en main, le composant choisi, la note choisie. Le premier test
  croyait la vue « Principale » active et aucun type en main ; il avait
  tort deux fois — une vue ajoutée devient l'active, et un MODÈLE en main
  dont le nom et le gabarit sont ceux d'un type du monde EST ce type
  (`TypeEnMain::retrouver`). Le test dit maintenant ce que l'état fait.
- **La recherche lit chaque mot dans la ligne ET dans ce qui l'englobe**,
  sans casse ni accent (`plier`, la règle de la bibliothèque). « mur
  pierre » garde le type « Mur de pierre » avec ses éléments, dont aucune
  ligne ne dit « pierre » ; la dalle de pierre n'a pas « mur ». Un mot qui
  n'est que dans un ENFANT — le coin d'une fenêtre — garde son parent, avec
  lui seul. Le titre d'une rubrique répond : « toit » donne les toits, et
  la note qui en parle.
- **Montrer, c'est voir l'élément ENTIER, et rien devant lui.** En vol, le
  cadrage de `Vue::cadrer_depuis` sur sa boîte solide — du côté de sa face
  pour une note. En plan, au niveau qui le PORTE : le plus bas dont la
  coupe laisse voir sa couche du bas et qu'il atteint (`max.y ≥ y − 1`, la
  dalle du niveau), sinon un plan posé à sa base. En élévation, la coupe
  juste devant lui, du côté d'où l'on regarde, et le cadre à sa taille ; une
  note sur une face verticale tourne l'élévation pour être vue de face.
  Chaque cas est croisé à la caméra : les huit coins de la boîte tombent
  dans l'image, sous quatre caps en vol, deux caps et deux proportions en
  plan.
- **La règle du niveau a changé une fois.** « La coupe la plus basse
  au-dessus de sa base » montrait une fenêtre haute et une fondation sous
  dalle au niveau d'en DESSOUS, qui ne les porte pas. La règle se dit
  maintenant avec les deux conditions que la vue tient : la coupe laisse
  voir le bas — `Coupe::laisse_voir`, la règle de la visée —, et l'élément
  touche le niveau. Une fenêtre haute entre deux étages n'appartient à
  aucun : le plan se pose à sa base, et le message le dit.
- **Les proportions sont celles de la DERNIÈRE image**
  (`aspect_de_l_image`, relevé avec la caméra) : dans une fenêtre étroite, le
  cadre s'élargit en hauteur au lieu de rogner les côtés. Un test cadre sous
  16/9 puis 0,6.
- **Ce qui n'existe plus ne bouge rien.** Une ligne dont l'objet a disparu
  entre deux images — un élément que le fil vient de retirer — ne change ni
  la vue ni l'outil, et le message dit qu'il n'existe plus.
- **La demande de défilement TIENT jusqu'à ce que le titre soit à
  l'écran — et c'est maintenant mesuré.** La mutation qui la servait
  d'office survivait, et j'ai failli retirer la garde : en Édition, sous la
  Forme, sous le Dégradé, egui achève seul le défilement demandé une fois.
  Mais une grille NEUVE fait rejouer l'image — la fiche du Mètre, sa mesure
  posée : 61 passes pour 60 images —, et la passe jetée dessine la grille
  au plus étroit. Servie là, la demande visait une place qui n'existe pas :
  le titre ne se peignait plus du tout. C'est le piège de l'assistant de
  dégradé (`CLAUDE.md`), retrouvé par la mutation et pas par la relecture.
  Le test joue les quatre inspecteurs, EXIGE qu'une passe ait été jetée, et
  veut le titre en HAUT de la vue — rien ne s'y peint au-dessus de lui —
  plutôt que « à l'écran » : c'est ce qui a tué la mutation qui défilait
  vers le bas.
- **Une seule règle pour la hauteur du plan** (`hauteur_de_plan`, bornée à
  `PLAN_Y`) : activer un niveau, reconnaître celui qui porte le plan,
  choisir celui qui montre une boîte. Un niveau tapé sous le fond du monde
  (`--niveaux "Fond:-100"`) posait le plan au fond en l'activant, mais
  `niveau_du_plan` comparait la hauteur NON bornée et ne le reconnaissait
  plus — la ligne courante disparaissait du navigateur. Le plan, lui, est
  toujours dans ses bornes : tout ce qui l'écrit les applique, jusqu'au
  décodeur des vues enregistrées.
- **Mutations : 74, puis 26, puis 7, toutes tuées.** La première série
  en a laissé 21, et chacune disait ce qui manquait : un titre de rubrique
  jamais relu (« Dalles » écrit en dur passait), une note regardée sur deux
  faces au lieu de six, un cadrage jamais MESURÉ (centre, marge,
  proportions), une image sans proportions jamais jouée, un quart de tour
  entamé qui s'achevait sur la vue montrée, un plan descendu à un niveau
  que la boîte n'atteint pas, une hauteur de niveau non bornée. Des tests
  pour chacune, et deux simplifications : une seule règle de hauteur de
  plan, le quart de tour remis à zéro sans condition. La deuxième série
  (les survivantes, et les lignes neuves) : 25 sur 26 — la dernière
  défilait vers le bas, et le test ne voulait que le titre « à l'écran ».
  La troisième, sur le seul défilement : 7 sur 7 une fois le Mètre joué.
- **Écarts assumés avec Revit.** Ni feuilles ni nomenclatures : il n'y a rien
  à imprimer. Pas de glisser depuis l'arbre vers la vue — un clic met en
  main, la vue pose. Les vues ne sont pas rangées par genre (plan,
  élévation) : une vue enregistrée garde tout ce dont son image dépend,
  c'est un onglet, pas un dessin.

### Les propriétés d'instance : un élément choisi, et ce qui le place

```bash
cargo test -p tf-ops --test elements -- modifier
cargo test -p tf-ops --test ouvertures
cargo test -p tf-app --test outils -- element
cargo test -p tf-app --test moteur -- la_fiche
cargo test -p tf-app --test interface -- element
cargo run --release -p tf-app -- ../titisite/public/codex --capture element.png --taille 1400x900 --monde D:\monde-essai --choisir "2 base=-57 x=4"
```

La palette « Propriétés » de Revit pour UNE instance. Ctrl + gauche avec un
outil d'élément (Mur, Dalle, Porte ou fenêtre, Toit), un clic dans le
navigateur, ou « Choisir » sous le curseur : l'élément est CHOISI, et sa
fiche « Élément » s'ouvre juste sous « Sous le curseur », dans les deux
modes — l'inspecteur y remonte s'il était défilé.

| Catégorie | La fiche règle |
|---|---|
| Mur | son type (parmi les murs), sa base, « Sur le niveau », un déplacement x / z |
| Dalle | son type, son DESSUS — elle pend sous le niveau, comme au tracé —, un déplacement |
| Toit | son type, sa base, un déplacement, et son sens quand la forme est orientée |
| Ouverture | son type, sa case le long du pan — bornée par ce que la pose accepte —, et pour une porte ses deux sens |

- **Le moteur** (`elements::modifier`) change le type et l'implantation d'un
  élément qui garde son NUMÉRO, donc son rang dans le composite : déplacé,
  un mur passe toujours sous ce qui a été posé après lui. Ses ouvertures le
  suivent — leur place se compte depuis son tracé —, et le tout tient en
  UNE entrée de journal, qui n'écrit que ce qui change entre les deux
  composites : remonter un mur de deux réécrit vingt cases, pas le mur.
  Retourner une porte serrée par un mur abaissé depuis ne bute pas sur lui :
  seule une BAIE qui change (sa case, son type) se revérifie comme une pose.
- **Les champs attendent « Appliquer »**, la règle du type en main : ils
  suivent le document quand il change sous eux, sauf modification en
  attente — et « Rétablir » les rend au document. Un déplacement se compte
  depuis le document, jamais depuis les champs, et un pas qui sortirait des
  coordonnées refuse TOUT le tracé, en le disant : un mur déplacé à moitié
  ne serait plus le même mur. Une ouverture ne se déplace pas — son mur la
  porte : c'est sa case qui la fait glisser le long du pan.
- **Ce que le moteur refuserait se dit AVANT d'envoyer**, par SA règle :
  `Document::verifier_modification`, une fonction pure du document que
  `modifier` appelle en premier et que la fiche appelle aussi. Puis
  l'emprise, la borne bon marché du rendu qu'une dalle de cent mille cases
  ferait payer à chaque image. Le croisement
  (`la_fiche_de_l_element_et_le_moteur_ne_se_contredisent_pas`) joue
  quatorze candidats par la fiche PUIS par le fil : chaque refus de la
  fiche est un refus du moteur, avec sa phrase ; chaque « modifié » se fait.
  Le seul refus que la fiche ne voit pas est le TERRAIN jamais généré :
  elle n'a pas le monde, et le test l'écrit.
- **La vue montre l'élément en bleu et, en ambre, où il irait** — les deux
  boîtes viennent de l'emprise du moteur, celle qui borne ce qu'une
  modification réécrit.
- **Échap le lâche, après le geste en cours** — pendant un tracé, il
  abandonne le tracé. Un autre monde le lâche aussi ; un élément qui
  disparaît (retiré, ou sa pose défaite) le lâche en le disant à la SUITE
  du compte rendu de l'action, qui vient d'arriver.
- **Mutations : 54, dont 46 tuées d'emblée.** Les huit survivantes ont
  chacune dit ce qui manquait. Six tests ou assertions : une baie qui change
  de PAN à case égale n'était revérifiée par aucun test ; ni le pan où une
  seule case tient (les deux bornes se touchent) ; ni le serrage du
  décalage affiché quand le document bouge sous un déplacement en attente —
  l'écart dépasse alors ce qu'un `i32` tient ; ni la phrase quand on
  rechoisit l'élément modifié, ou qu'on change d'élément sans rien avoir
  tapé — rien n'est « oublié » ; ni les cases possibles d'une ouverture,
  qui suivent le type TAPÉ et pas celui du document. Deux simplifications :
  la borne du plan recopiée dans « Sur le niveau », dans le tracé et dans
  l'élévation était morte — le plan est déjà borné partout où on l'écrit ;
  et la demande de défilement de la fiche se prend en une fois — rien
  au-dessus d'elle ne change de taille d'une image à l'autre, à la
  différence du navigateur. La reprise : 8 sur 8.
- **Écarts assumés avec Revit.** Un seul élément à la fois : choisir
  plusieurs murs pour leur changer le type ensemble viendra avec la
  sélection d'entités. Une ouverture ne change pas de mur — la retirer, puis
  la percer dans l'autre : posée avant son nouvel hôte, elle rendrait le
  document illisible.

### Le relief : élever, aplanir, mettre en pente

```bash
cargo test -p tf-ops --test terrassement
cargo test -p tf-app --test relief
cargo test -p tf-app --test gestes -- relief abaisser
cargo test -p tf-app --test moteur -- relief
cargo test -p tf-app --test interface -- fiche_du_relief fiche_de_la_pente
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-64,0,63,40,63" --elever 6 --sphere 20 --choix profil=rond
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-64,0,63,40,63" --pente "0,-30,0" "63,0,0" --choix forme=cone
# ce que coûte un trait : le monde de `semer` a sa surface vers y = 79
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,60,0,15,100,15" --elever 4 --sphere 8
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,60,0,255,100,255" --elever 4 --sphere 8
cargo run --release -p tf-app -- ../titisite/public/codex --capture pente.png --pente "cone remblayer 0,-10,0 40,-10,0" --curseur 720,250
```

Les outils de hauteur d'Axiom — *Elevation*, *Flatten*, *Slope* — en
trois opérations du catalogue (« Élever », « Aplanir », « Mettre en
pente ») et deux outils de la Conception, rangés dans le groupe Terrain à
côté de Sculpter :

| Geste, réglage | Effet |
|---|---|
| Relief (Ctrl+K), gauche | ÉLÈVE le terrain sous le pinceau, de la hauteur de la fiche |
| Relief, droit | l'ABAISSE d'autant |
| Relief, Ctrl + gauche | l'APLANIT à la hauteur de la case PRESSÉE, que la fiche retient |
| Pente (Ctrl+H), gauche | le DÉPART s'il manque ; sinon l'ARRIVÉE là où l'on presse, sur le terrain, et un trait qui met en pente depuis elle |
| Pente, Ctrl + gauche | déplace le départ, sans rien écrire |
| Pente, Ctrl + droit | pose l'arrivée et la TIENT : les traits suivants ne la déplacent plus |
| Pente, droit, Échap | oublie les deux points |
| Élever, Abaisser, Aplanir, Appliquer à la sélection | sur toute la sélection, forme libre comprise, sans pinceau |
| atténuation | la part de la distance au bord sur laquelle le relief s'adoucit — 0 % : une marche au bord ; 100 % : du bord jusqu'au cœur |
| profil | linéaire, doux (en S), rond |
| sens | niveler ; remblayer, qui ne fait que monter ; araser, qui ne fait que descendre |
| forme de la pente | rampe (la projection sur le trait départ → arrivée) ou cône (la distance au départ) |

- **La découpe du lissage, pour la même raison.** Une colonne bouge selon
  ce qui l'ENTOURE — sa distance au bord de la forme —, ce qu'aucune vue de
  chunk ne voit. Donc une passe de LECTURE (la surface de chaque colonne,
  la sélection et une case au-dessus), un calcul PUR (la carte VISÉE, qui
  se teste sans monter un monde), et une écriture à portée `Colonne` qui
  ne fait qu'appliquer, bornée à ce qui change (`boite_d_ecriture`). Rien
  ne change : rien ne se décode, rien ne s'écrit.
- **La forme ne dit que QUELLES colonnes bougent** — son emprise au sol,
  jugée par section d'abord. Chacune bouge d'autant plus qu'elle est loin
  du BORD : la distance euclidienne EXACTE à la plus proche colonne du
  dehors, en entiers (l'enveloppe de paraboles de Felzenszwalb et
  Huttenlocher, frontières gardées en fractions), croisée à la recherche
  exhaustive. Le bord et pas le centre : le long d'un trait, un centre
  ferait une file de bosses, le bord fait une crête ; et un lasso
  s'adoucit selon sa forme, pas selon sa boîte.
- **La surface bouge avec sa PEAU** : le bloc du dessus (la fleur, la
  neige), celui d'en dessous (l'herbe) et le remplissage de la troisième
  case (la terre), lus dans le monde colonne par colonne. Une fleur ne
  devient pas une tour de fleurs — le défaut connu du lissage, qui ne se
  recopie pas —, une dune reste en sable. Descendre repose la peau plus
  bas, et l'air prend le reste.
- **Ce qui n'est pas à nous ne bouge pas.** Une colonne dont le premier
  bloc plein dépasse la sélection — sous un surplomb, un arbre — ne se
  creuse pas par en dessous ; une colonne sans sol ne se remplit pas : on
  n'invente pas de terrain. Les trois airs ne sont pas du sol.
- **La rampe est exacte en entiers** : la projection est une fraction
  serrée à [0, 1], arrondie au plus proche, les moitiés en s'éloignant de
  zéro — la règle de `f64::round`, sans un flottant. Le cône passe par une
  racine correctement arrondie, la même sur toutes les machines.
- **Un trait = UNE opération**, journalisée sous le nom de son geste
  (« Relief · élever », « Relief · abaisser », « Relief · aplanir »,
  « Pente ») et répétée en symétrie comme les autres gestes. Elle lit la
  boîte que ses hauteurs demandent (`GesteRelief::boite`) : les colonnes
  du trait, de deux cases sous la plus basse — la peau — jusqu'à ce que la
  plus haute doit atteindre, serrée à la hauteur du monde ; jamais le toit
  d'au-dessus. Croisé à une union recalculée à la main, hauteur de départ
  par hauteur de départ.
- **Ce que le moteur lira, la fiche le lit** : hauteur et niveau passent
  par le NORMALISEUR — une hauteur tapée hors bornes est serrée comme le
  moteur la serrera, et un nombre démesuré ne fait pas déborder la boîte.
  La pente se refuse AVANT le trait, avec les mots du moteur
  (`construire`), quand ses deux points sont sur la même colonne. Le trait
  prend la couleur du pinceau de sculpture qui fait la même chose :
  ajouter pour élever, creuser pour abaisser, lisser pour aplanir et la
  pente.
- **L'aperçu de la pente** joint le DESSUS des deux cases — la hauteur que
  la pente y donne —, pâle tant qu'il suit le curseur, net une fois
  l'arrivée posée ; un trait en travers à chaque bout d'une rampe, le
  cercle de son rayon pour un cône. Pendant un trait, il montre les points
  du TRAIT, figés à la pression.
- **Mutations : 86 sur le moteur, 86 tuées ; 71 sur la coque, 65 tuées
  d'emblée.** Les six survivantes ont chacune dit ce qui manquait. Quatre
  sur le SIGNE : rien ne disait qu'une hauteur nulle s'appelle « élever »
  — ni au journal, ni sur le bouton de la sélection, ni dans la couleur du
  trait ; aucun bouton ne la commence, mais la fiche peut la tenir. Une sur
  la brosse, que rien ne regardait avant le clic. La sixième était une
  garde morte : l'arrivée tenue EST le point où le trait commence, la
  reposer ne la déplace pas — la garde est partie. La reprise : 7 sur 7,
  dont deux mutants neufs contre la version simplifiée.
- **Ce que coûte un trait**, sur le monde de `semer`, `editer --elever 4`,
  médiane de trois : un coup de pinceau de 16 × 16 colonnes, **6 ms** ;
  une sélection de 256 × 256, **67 ms** ; de 512 × 512, **116 ms**. La
  lecture paie la BOÎTE, pas l'emprise : un disque de rayon 8 dans une
  boîte de 256 × 256 coûte encore **43 ms** — ce que paie un trait en
  diagonale de 256 blocs. C'est sous le dixième de seconde, une fois au
  relâcher et pas à chaque image : rien à optimiser tant qu'un usage ne le
  réclame pas.
- **Pas encore** : un aperçu du RÉSULTAT — le trait se voit par son
  contour, comme la sculpture ; une pente en courbe ; une rugosité.
- **L'écart avec Axiom n'est pas mesuré.** Sa documentation ne se lit plus
  en ligne — ses pages répondent « Page not found » : les gestes suivent
  ce qu'on connaissait de l'outil, ses réglages exacts n'ont pas été
  comparés.

### Autour d'un axe : réseau, révolution, torsion

```bash
cargo test -p tf-ops --lib axe
cargo test -p tf-ops --test axe
cargo test -p tf-app --test axe
cargo test -p tf-app --test interface -- un_champ_de_position un_bouton_de_position le_champ_de_bloc_d_une_fiche
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "40,-60,8,55,-40,11" --reseau "48,0,32" 6
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "20,-60,30,22,-30,30" --revolution "16,0,30" 360
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "10,-60,10,18,-20,14" --torsion 90 --choix sens=antihoraire
cargo run --release -p tf-app -- ../titisite/public/codex --capture reseau.png --operation reseau --param axe=4,0,32 --param nombre=6
cargo run --release -p tf-app -- ../titisite/public/codex --capture torsion.png --operation torsion --param angle=120
```

Le *Modify* d'Axiom en trois opérations du catalogue, qu'on trouve aussi
dans la palette à « //array », « //revolve » (ou « //lathe ») et
« //twist ». Toutes trois tournent autour d'un axe VERTICAL, dont seule la
colonne compte :

| Opération, réglage | Effet |
|---|---|
| Réseau, axe | la colonne autour de laquelle les copies tournent |
| Réseau, nombre | 2 à 360 exemplaires, l'original compris |
| Réseau, angle | 360 : un tour, les copies espacées de 360/N ; moins : la dernière AU BOUT de l'angle, donc espacées de angle/(N − 1) — la règle des réseaux polaires de la CAO |
| Révolution, axe et angle | la sélection est un PROFIL : chaque colonne du secteur balayé prend le bloc du profil qui est à SA distance de l'axe, à sa hauteur |
| Torsion, angle | jusqu'à 720°, autour du centre de la sélection : la couche du bas reste, celle du haut tourne de l'angle, chacune entre les deux au prorata de sa hauteur |
| sens | horaire (vu d'en haut, le sens de `Rot90`) ou antihoraire |
| avec l'air | l'air de la sélection écrase ce qui est à l'arrivée ; sans, il est sauté |

- **Un angle libre, et le même monde sur toutes les machines.** Rien ne
  garantit `f64::sin` au bit près d'une bibliothèque à l'autre : deux
  machines poseraient le même réseau sur deux jeux de cases, et un journal
  rejoué ailleurs ne referait pas ce qu'il croit refaire. L'angle est un
  rationnel de degrés réduit AVANT tout flottant — un quart de tour reste
  exact —, ramené à [0, 45°], où sinus et cosinus sont une série de Taylor
  (jusqu'à x¹³ et x¹²) passée en virgule fixe sur 2³⁰. La table a son
  empreinte figée, et elle est croisée à la bibliothèque à une unité près.
  Un terme de la série qui ne changeait aucun arrondi est parti :
  l'empreinte n'a pas bougé.
- **Les blocs se TIRENT** : chaque case d'arrivée prend la case de départ
  qui contient l'image réciproque de son centre — deux additions par
  colonne le long d'une rangée (`Axe::rangee`), croisées au calcul direct.
  Aucun trou, aucune case écrite deux fois ; un bloc peut se répéter ou
  manquer, comme dans toute rotation sur une grille, mais rien n'est
  inventé. Les états tournent du quart LE PLUS PROCHE de l'angle ; à 45°
  pile, l'égalité va au quart suivant dans le sens horaire, d'un côté
  comme de l'autre.
- **Les coffres se POUSSENT**, parce qu'un coffre tiré se PERD : sa case
  peut n'être l'antécédent d'aucune case d'arrivée, et il partirait avec
  son contenu. Mesuré en flottants sur un carré de 160 × 160 : **17 %** des
  coffres perdus à 45°, 13 % à 30°, 2,5 % à 10°. Chacun va donc où arrive
  le centre de SA case ; si un autre y est déjà, à la plus proche case
  libre, anneau par anneau, et son bloc le suit. Un coffre posé sur de
  l'air n'a pas de bloc qui le porte : il est sauté et pas compté — même
  avec l'air, et surtout dans une révolution, qui le sèmerait sur chaque
  colonne de son rayon.
- **La boîte d'arrivée est la préimage EXACTE**, en rationnels sur 128
  bits. Ce fut d'abord une marge d'un bloc de chaque côté, qui faisait
  décoder et réécrire des chunks pour rien. Elle contient toute colonne que
  la rangée fait venir de la sélection, et aucune autre : croisé sur 2 400
  tirages, l'axe jusqu'à un milliard de blocs de la sélection. Les BORNES
  rendues sont celles de ce qui est vraiment posé : une colonne vide de la
  sélection n'y compte pas, et une copie qui ne reçoit rien n'arrête pas
  les suivantes.
- **Tout ce qui peut échouer se juge AVANT de lire** : des coordonnées
  hors des entiers du jeu, le plafond d'octets de chaque boîte d'arrivée —
  une révolution autour d'un axe lointain balaierait un disque immense :
  elle se refuse d'entrée, au lieu de travailler des minutes pour rien —,
  le terrain jamais généré où une torsion poserait. Puis UNE entrée de
  journal ; une copie qui échoue défait celles d'avant, une torsion dont la
  pose refuse rend le build tel qu'il était.
- **La révolution lit son profil comme sa SILHOUETTE** : à distance et
  hauteur égales, une case bâtie l'emporte sur l'air, la première bâtie
  dans l'ordre YZX sur les suivantes. Moins d'un tour part de la direction
  du profil — son centre vu de l'axe ; un profil centré sur l'axe part de
  l'est. Seules les colonnes du SECTEUR sont visitées : un quart de tour
  autour d'un axe lointain ne paie pas le disque entier, et un secteur
  plus étroit que l'écart entre deux colonnes ne pose rien.
- **La torsion fait comme la rotation sur place** : lire, tourner en
  mémoire, vérifier que tout peut ARRIVER, effacer la forme, reposer —
  chaque couche sa rotation exacte, chaque coffre une seule fois. Une
  seule couche n'a pas d'« entre » : elle se refuse, en disant d'agrandir
  la sélection vers le haut ou de « Tourner sur place ».
- **Dans la coque** : un champ de POSITION se remplit d'un clic — la case
  visée, figée quand la souris vient sur l'inspecteur, ou le centre de la
  sélection ; sans visée ni sélection, le bouton s'éteint et dit pourquoi
  au survol. La vue montre ce que l'opération ferait : l'axe, la boîte de
  chaque copie, les arcs que balaie le profil, la couche du haut tordue et
  l'hélice de ses coins. Les coins sont ceux du MOTEUR (`Axe::coins`) : un
  quart de tour y tombe juste sur les cases, et une torsion que le moteur
  refuserait ne se montre pas.
- **Mutations : 93 sur le moteur, 82 tuées d'emblée.** Huit survivantes
  ont dit le test qui manquait : une copie qui ne reçoit RIEN — son
  image tombe entre les cases — ne doit ni arrêter le réseau ni le
  refuser ; une colonne vide ne compte pas dans les bornes ; avec l'air,
  l'air de la sélection écrase son arrivée ; un secteur plus étroit
  qu'une colonne, une torsion d'air, et le plafond de la torsion, que rien
  ne tenait. Une neuvième a trouvé une FAUTE : la règle de la silhouette
  départageait deux cases d'air, ce qui ne se voyait qu'à un coffre posé
  sur de l'air — qu'une révolution avec l'air semait alors sur chaque
  colonne de son rayon. La règle tient maintenant en « l'air ne garde
  jamais sa place », et un coffre sur de l'air ne suit plus. Une dixième
  est équivalente : à un demi-tour PILE, les deux lectures du secteur sont
  le même demi-plan, ce que le code dit maintenant. La onzième était mal
  formée — elle gardait le `?` qui faisait tout le travail ; réécrite,
  elle est tuée, et le test interdit désormais TOUTE écriture, parce
  qu'un effacement défait ne se distingue pas d'un effacement jamais
  fait. Deux mutants faisaient tourner les tests sans fin — tués, mais
  sans dire où : le plafond de `Bornes::boite` se vérifie maintenant
  SEUL, et sa mutation tombe en une seconde. La reprise : 16 sur 16, dont
  six mutants neufs contre la version simplifiée.
- **Mutations de la coque : 62, une survivante, équivalente.** Le premier
  passage en a laissé trois sur 52, chacune sur un dessin qui SEMBLAIT
  vérifié : le rayon intérieur pris au premier coin du profil plutôt qu'à
  sa case la plus proche — le seul profil à l'ouest de l'axe vérifiait
  que chaque arc tombait sur UN des deux rayons, pas qu'il y avait les
  deux ; x et z échangés dans l'arc — invisible sur un quart de l'est au
  sud, qui est sa propre image dans la diagonale ; les deux bouts posés
  en bas — on en comptait deux, pas un en bas et un en haut. Ces tests
  ont trouvé un défaut : un profil d'UNE colonne traçait chaque arc deux
  fois, et ses bouts en traits de longueur nulle. Les rayons se
  dédoublent maintenant, le rayon nul — l'axe, déjà tracé — s'écarte :
  dix mutants de plus, tous tués. Enfin `Aide::de`, publique et appelée
  par personne, est partie : les douze aides des fiches se bâtissent par
  une seule macro (`aide!`), qui n'emprunte que les champs qu'elle lit.
  Sa mutation du bloc visé a survécu — aucun test ne regardait le bloc
  visé arriver jusqu'à une fiche ; il est écrit. La survivante : les
  points de la fiche d'un TYPE, où aucun champ de position ne se dessine
  — le code le dit.
- **Ce que coûte une opération**, sur le monde de `semer` — du terrain
  PLEIN —, `editer` en version optimisée, médiane de trois : un réseau de
  huit exemplaires d'un bloc de 48 × 32 × 48 (516 000 cases posées, 112
  chunks), **47 ms**, 57 ms quand les copies tombent à 45° ; la révolution
  d'un profil de 128 × 32 en un disque de 1,6 million de cases (224
  chunks), **58 ms**, et 19 ms pour son quart ; la torsion d'un quart de
  tour d'un bloc de 128 × 64 × 128 — un million de cases lues, effacées et
  reposées —, **75 ms**. Les exemples du `CLAUDE.md` restent sous
  20 ms. Sous le dixième de seconde, une fois par clic : rien à optimiser
  tant qu'un usage ne le réclame pas.
- **Pas encore** : un axe horizontal (une arche par révolution autour de
  X), un réseau le long d'un chemin, une spirale (une torsion qui monte),
  un aperçu du RÉSULTAT en blocs — la vue montre les boîtes et les arcs,
  pas les cases.
- **L'écart avec Axiom n'est pas mesuré.** Sa documentation ne se lit plus
  en ligne ; ces trois opérations suivent ce qu'on connaissait de l'outil,
  pas ses réglages exacts.

### Remplissage : le pot de peinture et « Remplir par diffusion »

```bash
cargo test -p tf-ops --test remplissage
cargo test -p tf-app --test outils -- pot fuite
cargo test -p tf-app --test gestes -- pot
cargo test -p tf-app --test interface -- la_fiche_du_pot
cargo test -p tf-app --test moteur -- pot fuite
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "36,6,36,50,18,50" --remplissage minecraft:glass "42,11,42" --choix bord=refuser
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "36,6,36,50,18,50" --remplissage minecraft:glass "42,10,42" --choix etendue=bassin
cargo run --release -p tf-app -- ../titisite/public/codex --capture pot.png --pot "bassin 6" --curseur 720,250
cargo run --release -p tf-app -- ../titisite/public/codex --capture fuite.png --pot "volume 6 40,1,29 est" --curseur 720,250
```

Le *Floodfill* d'Axiom, et le `//fill` et le `//fillr` de WorldEdit : ce qui
est RELIÉ au départ et lui RESSEMBLE prend le bloc. Deux entrées pour le
même moteur — l'outil **Pot de peinture** (Ctrl+G) de la Conception, d'un
clic, et l'opération **« Remplir par diffusion »** du catalogue, qu'on
trouve à « //fill » dans la palette, sur une sélection dessinée.

| Réglage | Effet |
|---|---|
| Étendue **volume** | les six directions |
| Étendue **à plat** | le plan de la face visée — un sol sans ses murs, un mur sans son plafond |
| Étendue **sous le départ** | les six directions, jamais au-dessus du départ : le `//fillr`, qui descend dans les poches et en remonte |
| Étendue **bassin** | comme l'eau : la couche du départ, puis une couche de plus tant qu'elle ne fuit pas ; la couche qui déborde ne reste pas, et la hauteur atteinte est rendue |
| Continue par **même bloc** / **même état** | le chêne sous toutes ses orientations, ou l'escalier exact ; depuis l'air, les trois airs (air, air des grottes, vide) ne font qu'un vide |
| Bord **rogner** / **refuser** | le bord de la sélection fait mur, ou une région qui le touche est refusée, la case par où elle sort NOMMÉE (`Erreur::Fuite`) |

**Comment.** Une lecture — la sélection et une case autour, pour savoir si
la région sort —, une diffusion PURE sur l'extrait (une file d'indices, un
champ de bits des cases vues, et un jugement par ÉTAT, pas par case), puis
une pose dans la forme libre qu'est la région (`Forme::Cases`) : l'étage
palette là où elle couvre une section entière, UNE entrée de journal. La
lecture se pèse avant d'être faite, 13 octets par case, et se refuse
au-delà de la garde du moteur.

**Le pot** part DEVANT la face visée au clic gauche (remplir le vide d'une
pièce), DU bloc visé au clic droit (remplacer ce qui lui est relié) ; la
face donne le plan d'« à plat ». Sa boîte est une PORTÉE autour du départ —
32 blocs, de 1 à 128, coupée par le haut et le bas du monde —, montrée pâle
avant le clic. Il REFUSE par défaut une région qui sort de sa portée, à
l'inverse de la fiche : cette boîte, personne ne l'a dessinée, et un seau
qui fuit par une porte ouverte poserait un cube de verre de 65 blocs dans
la plaine. Refusé, il marque en ROUGE la case par où la région sort, et un
trait dans le sens de la sortie ; la marque reste jusqu'à Échap, un autre
remplissage, ou la prochaine écriture — un échec qui n'écrit rien la
laisse, puisque le trou est toujours là. En symétrie, il se répète sur
chaque image.

- **La diffusion est croisée à une diffusion LENTE**, écrite autrement — une
  file de coordonnées, un ensemble trié, chaque couche du bassin
  recalculée comme une région entière sous son plafond —, sur **trois mille extraits** tirés au hasard :
  chaque étendue, chaque face, les deux bords, des sélections qui
  débordent de l'extrait, des départs dehors. Même région case pour case,
  même dessus de l'eau, et une fuite est toujours une case que la lente
  relève aussi. Le test exige d'avoir vu plus de 300 fuites, 1 000 régions
  non vides et 50 bassins qui montent : un tirage qui n'en produirait pas
  ne prouverait rien.
- **Un état ne se juge qu'une fois** : la ressemblance est mémorisée par
  état, et le test compte les questions posées — quatre (air, air des
  grottes, pierre, terre) pour une salle de mille cases.
- **Sur une save d'essai** (`semer`, puis une salle de 6 × 5 × 7 creusée
  dans un bloc de pierre) : 210 cases en volume, 210 en bassin avec « l'eau
  jusqu'en y = 14 », 126 sous un départ posé au milieu de la salle ; et,
  avant la salle, depuis l'air du terrain, le refus « elle sort de la
  sélection par le bas, en (42, 5, 42) ». Annulé, le monde revient au bit
  près.
- **Le plafond du pot** se croise à la garde du moteur : 128 blocs de
  portée, c'est 259³ cases lues — 17,4 millions, 226 Mo d'un coup —, et le
  test exige que la fiche annonce ce chiffre-là.
- **Une région qui traverse le plan de symétrie** est remplie par chaque
  image : avec un bloc orienté, la dernière image l'emporte sur leurs cases
  communes. Les deux sont justes ; c'est l'écart de tout geste répété.
- **Mutations : 85, toutes tuées au second passage.** Le premier en a
  laissé trois, chacune sur une JONCTION qu'aucun test ne traversait : la
  hauteur de l'eau, calculée par la diffusion mais jamais relue dans le
  compte rendu de l'OPÉRATION — le test de bout en bout remplissait en
  volume, où elle ne vaut rien ; la phrase de la fuite, vérifiée dans la
  réponse du fil mais pas dans `texte()`, que la coque recopie dans la
  barre d'état ; et la portée au bout des entiers, saturée sur deux de ses
  quatre bouts seulement. Trois tests, aucune ligne de code changée. Hors
  compte, et dit : la graine que le pot envoie comme tout geste (il ne
  tire rien au hasard, sa mutation est équivalente), et le clic de la
  fenêtre, qui ne fait qu'appeler `remplir_ici`.
- **Ce que coûte un remplissage**, sur le monde de `semer`, `editer` en
  version optimisée, médiane de trois — l'opération entière, lecture,
  diffusion et pose : une pièce de 30 × 10 × 30 (9 000 cases) dans la
  portée par défaut, 3,9 Mo lus, **9 ms** ; une salle de 200 × 50 × 200
  (2 millions de cases) dans une sélection qui l'enserre, 45 Mo lus,
  **153 ms**, et **126 ms** en bassin, cinquante couches montées une à une ;
  la même salle lue dans la boîte du pot réglé au plafond, 168 Mo,
  **237 ms**. Sous le quart de seconde à fond, une fois par clic : rien à
  optimiser tant qu'un usage ne le réclame pas.
- **Pas encore** : la RÉGION dans la vue avant le clic (la vue montre la
  portée, pas les cases), un mélange de blocs au lieu d'un bloc, une
  diffusion par les arêtes et les coins.
- **L'écart avec Axiom n'est pas mesuré.** Sa documentation ne se lit plus
  en ligne ; le pot suit ce qu'on connaissait de l'outil, pas ses réglages
  exacts.

### Le tampon : un plan d'un clic, tiré au hasard mais rejouable

```bash
cargo test -p tf-app --test tampon
cargo test -p tf-app --test outils -- tampon presse
cargo test -p tf-app --test moteur -- tampon repere_du_tampon plan_change
cargo test -p tf-app --test interface -- la_fiche_du_tampon
cargo run --release -p tf-app -- ../titisite/public/codex --capture tampon.png --importer porte.litematic --tampon "tourner 3" --curseur 720,250
cargo run --release -p tf-app -- ../titisite/public/codex --capture tampon.png --tampon "tourner retourner; plans\arbres\chene.schem; plans\arbres\bouleau.schem" --curseur 720,250
```

Le *Stamp* d'Axiom : l'outil **Tampon** (Ctrl+U) de la Conception pose
d'un clic le presse-papiers, ou un plan tiré parmi ceux qu'on a pris dans
la bibliothèque, CONTRE la face visée et centré sur elle — sur un sol son
pied est sur la case de pose, sous un plafond il pend, contre un mur il s'y
adosse. L'outil reste en main : on sème.

| Réglage | Effet |
|---|---|
| Source **presse-papiers** | ce qu'on vient de copier ou d'importer ; un presse-papiers neuf garde le tampon en main et le prend pour source |
| Source **plans** | jusqu'à seize plans de la bibliothèque, chacun son POIDS, de 1 à 9 : un plan qui pèse 9 tombe neuf fois plus souvent qu'un plan qui pèse 1 |
| **Tourner au hasard** | un des quatre quarts de tour, « telle quelle » comprise |
| **Retourner au hasard** | un des deux miroirs, ou aucun — sans l'un ni l'autre, l'orientation est celle de Ctrl+R et Ctrl+M, et ces deux touches DISENT qu'elles attendent quand le hasard est coché |
| **Poser aussi l'air** | non par défaut : on sème des arbres sur un terrain, on ne creuse pas une boîte autour de chacun |

**Le tirage est un NUMÉRO, pas un état.** Le plan et l'orientation se
hachent sur la graine du projet et le numéro du tirage (`hash3`, un sel par
question, figés) ; chaque pose passe au numéro suivant, le clic droit aussi,
Ctrl + droit revient au précédent. Hacher la case visée aurait changé le
plan à chaque bloc survolé — on viserait un chêne et poserait un bouleau ;
ici l'aperçu ne bouge que quand on le demande, et ce qu'il montre EST ce
que le clic envoie : la boîte, le repère, la ligne « Prochain » de la fiche
et la commande lisent la même fonction (`Etat::pose_du_tampon`). Le journal
garde la POSE — le plan, sa case, son orientation —, pas le tirage :
rejouer ne retire rien au sort.

**Les plans se lisent dans le fil moteur** (`Commande::ChargerPlans`) : à
l'ajout, puis gardés tant que leur taille et leur date ne changent pas, et
relus aussi après une lecture ratée — un fichier qu'un autre programme
tenait ouvert se lit à la seconde tentative sans avoir changé. Un plan qui
ne se lit pas le dit dans la fiche, et le tirage qui le désigne le dit sans
rien envoyer ; tant que le fil n'a pas répondu, ce tirage attend « en cours
de lecture ».

**Le repère en L**, sur le dessus de la boîte, montre où tombe la case
(0, 0) du plan tel qu'on l'a rangé, le bout de sa première rangée (le bras
long, en rouge : le x du plan) et la direction de sa première colonne (le
bras court, d'une demi-case, en bleu : son z) — les axes propres d'un
composant, aux couleurs de SketchUp. Il se calcule par la règle du
presse-papiers (`TransfoBoite::case_apres`), pas par une seconde formule.
La première capture ne le montrait pas : dans l'ambre du contour, vu de
biais, il se confondait avec les arêtes du dessus.

- **L'aperçu est croisé au fil.** Un plan de trois blocs distincts — or au
  coin, diamant au bout de la rangée, émeraude au bout de la colonne — est
  tamponné dans chaque orientation, et chaque bloc se retrouve sous la
  pointe du repère qui le désigne (`le_repere_du_tampon_tombe_sur_ce_que_le_fil_pose`).
  Vingt-quatre clics de suite : chaque commande porte de quoi recalculer
  exactement la boîte que l'aperçu montrait, et le tirage avance d'un cran.
- **Les parts du tirage se mesurent** sur 60 000 tirages, à ±1,2 % : les
  poids, les orientations à parts égales, le plan et l'orientation
  indépendants l'un de l'autre. La suite d'une graine est FIGÉE par une
  empreinte de seize tirages : changer un sel la ferait tomber.
- **« Rien n'a changé » dit maintenant pourquoi.** Un tampon cliqué deux
  fois au même endroit ne trouve rien à écrire et le dit — « le monde porte
  déjà ce qu'il pose » — au lieu d'accuser le terrain, comme le collage le
  faisait jusqu'ici dans ce cas.
- **Mutations** : 84 mutants (`tampon.rs`, `etat.rs`, `moteur.rs`,
  `scene.rs`), tous tués. Le premier passage en laissait quatre, et chacun
  était un vrai trou : un plan SEUL au poids de départ n'était tiré nulle
  part (refuser un total de un passait), la phrase de la pose n'était
  comparée qu'à elle-même (elle pouvait écrire deux fois la largeur),
  l'empreinte du cache pouvait oublier la TAILLE (le test changeait aussi
  la date), et le libellé d'un tampon du presse-papiers ne se lisait dans
  aucune séance. Restent hors mutation, écrites comme telles, deux
  économies : le retour anticipé du cache dans `garder_plan` et le
  `retain` de `charger_plans` — les retirer relit ou garde trop, sans rien
  changer à ce qui est posé.
- **Pas encore** : la symétrie, un décalage tiré au hasard, poser au
  pinceau le long d'un trait (une forêt d'un geste), et l'aperçu des BLOCS
  du plan — la vue montre sa boîte et son repère.
- **L'écart avec Axiom n'est pas mesuré.** Sa documentation ne se lit plus
  en ligne ; le tampon suit ce qu'on connaissait de l'outil, pas ses
  réglages exacts.

### La nomenclature : ce qu'il faut réunir pour bâtir

```bash
cargo test -p tf-ops --test recensement --test nomenclature
cargo test -p tf-app --test moteur -- nomenclature
cargo test -p tf-app --test outils -- nomenclature
cargo test -p tf-app --test interface -- nomenclature amener listes
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,60,0,31,90,31" --nomenclature
cargo run --release -p tf-ops --example recensement
cargo run --release -p tf-app -- ../titisite/public/codex --capture nomenclature.png --monde D:\monde-essai --nomenclature
```

Les *nomenclatures* de Revit, pour un build : la section « Nomenclature »
de l'inspecteur (*Affichage › Nomenclature de la sélection*, ou ses deux
boutons) dit ce que la sélection — sous sa forme — ou le presse-papiers
demande de RÉUNIR, objet par objet, et range chaque quantité en boîtes de
shulker et en piles. « Copier » la donne à un tableur : des colonnes
séparées par des tabulations, dont les trois dernières redonnent la
quantité. Deux étages, chacun son test.

**Le recensement** (`tf-ops/src/recensement.rs`) compte les ÉTATS que la
sélection porte, section par section, sans rien matérialiser :

| Section | Comptée | Coût |
|---|---|---|
| d'un seul bloc, dans la forme | le volume de sa part de la sélection — même bordée par la boîte | O(1) |
| d'un seul bloc, coupée par la forme | case par case, sans rien dépacker | O(cases) |
| couverte de bout en bout | l'histogramme de ses indices, sans une coordonnée | O(4 096) |
| en bordure | case par case | O(cases) |
| hors de la sélection ou de la forme | rien — elle n'est pas même décodée | 0 |

Ce qui n'existe pas — une région absente, un chunk que le jeu n'a pas fini
de générer — ne compte pas et se COMPTE à part ; une charge illisible est
une ERREUR, jamais de l'air. Deux entrées de palette du même état comptent
ensemble (l'étage palette ne dédoublonne pas), et un indice hors palette
ne compte pas : `//copy` y laisse de l'air.

**La nomenclature** (`tf-ops/src/nomenclature.rs`) passe des cases aux
objets, en fonction pure :

| Ce que la case porte | Ce qu'on réunit |
|---|---|
| une porte, un lit, une grande fleur (`half=upper`, `part=head`) | un objet, compté sur sa moitié basse |
| une dalle double (`type=double`) | deux dalles |
| trois bougies, quatre cornichons, huit couches de neige | trois, quatre, huit |
| un lichen sur trois faces, une liane sur deux | trois, deux — une clôture, qui porte les mêmes propriétés, une seule |
| une torche, un panneau, une tête MURAUX | la torche, le panneau, la tête |
| un pot fleuri, un gâteau à la bougie | le pot ET la plante, le gâteau ET la bougie |
| une culture, du varech, un fil de redstone | ce qu'on plante (graines, carotte…), le varech, la poudre |
| de l'eau ou de la lave SOURCE, une colonne de bulles | un seau ; ce qui coule ne se pose pas |
| un chaudron plein | le chaudron |
| de l'air, la tête d'un piston, un piston en mouvement | rien |
| du feu, un portail, de la glace givrée | rien — mais compté à part et NOMMÉ : aucun objet ne les pose |
| un `minefield:*` | lui-même — moitié haute et dalle double comprises : les règles se lisent sur les PROPRIÉTÉS |

Une pile vaut 64, 16 pour un panneau ou une bannière, 1 pour un lit, un
gâteau, une boîte de shulker, un seau ; un `minefield:*` compte 64, le
serveur ne publie pas les siennes.

**Relevée dans le fil, NUMÉROTÉE.** `Commande::Recenser` part avec un
numéro, et seule la réponse à la DERNIÈRE demande se montre, une seule
fois. Un relevé raté revient sous son numéro et le dit, en laissant à
l'écran la liste d'avant : un échec anonyme laisserait la demande
pendante. Pendant qu'il court, la section dit « relevé en cours… » ;
reçu, il revient à l'écran (`amener_jusqu_ici`). Il se marque PÉRIMÉ quand
ce qu'il recense change — la sélection, sa forme, le monde (une écriture,
une annulation, un refaire), le presse-papiers —, et s'oublie avec le
monde.

- **Croisé à la copie.** Un monde se recense comme `//copy` suivi d'un
  comptage case par case, au bloc près (`un_monde_se_recense_comme_il_se_copie`,
  chunks déportés et inachevés compris) ; une section comme `Section::get`
  sur 400 extraits — homogène, bariolée, à doublons de palette ; une boîte,
  une bordure, un ellipsoïde, des cases —, et chaque manière de compter y
  passe au moins une fois.
- **Mesuré** (`examples/recensement.rs`, médiane de 5, terrain de 16 × 16
  chunks, croisé état par état à la copie à chaque passage) :

  | Sélection | Cases | Recensement | Copie | Sections d'un bloc · entières · en bordure | Mémoire de la copie |
  |---|---:|---:|---:|---|---:|
  | alignée | 12 582 912 | 45,2 ms | 156,4 ms | 768 · 2 304 · 0 | 50,3 Mo |
  | décalée d'un bloc | 12 258 040 | 44,8 ms | 152,4 ms | 768 · 1 568 · 736 | 49,0 Mo |
  | sphère de rayon 90 | 3 106 137 | 38,8 ms | 275,2 ms | 44 · 442 · 578 | 50,3 Mo |

  3,5, 3,4 et 7,1 fois plus vite — et une section en mémoire au lieu de la
  sélection entière.
- **Sur la démo à toits** (`editer --nomenclature`, 64 × 65 × 64) : 1 463
  objets en 9 lignes, 41 ms pour 66 560 cases recensées ; les 12 chunks
  jamais générés sont dits.
- **Mutations** : 150 mutants sur `recensement.rs`, `nomenclature.rs`, le
  fil (`moteur.rs`), l'état et la section de l'inspecteur — tous tués, après
  avoir trouvé treize trous : une bougie forgée à zéro qui ne comptait plus
  pour un objet, trois bougies sur deux cases comptées trois fois au lieu de
  six, la ligne d'état dont trois morceaux pouvaient se taire, une demande
  d'amener servie au milieu du dépliement quand rien ne défile, deux sections
  dont la demande était volée par une liste plus bas, des boutons qu'on
  pouvait laisser allumés sans rien voir (le refus de l'état cachait le
  bouton ; seul le message, inchangé, le trahit), et une absence vérifiée
  sous la ligne de flottaison. Une liste vide ne montre plus son en-tête :
  « aucun objet à réunir » quand il n'y a que du feu, « que de l'air »
  sinon. Hors mutation, délibérément : le saut des sections avant décodage
  (une garde de performance, tenue par le croisement avec la copie) et le
  nom d'une commande qui n'écrit rien.
- **Pas encore** : la taille de pile des `minefield:*` (le serveur ne la
  publie pas), le texte pour tableur depuis la ligne de commande, une
  nomenclature PAR NIVEAU ou par élément typé — celle de Revit —, et ce
  qu'un coffre CONTIENT : la liste compte ce qui est posé, pas l'inventaire.

### Les figures : cercle, ellipse, polygone régulier

```bash
cargo test -p tf-ops --test figure
cargo test -p tf-app --test gestes -- figure mode_de_trace rayon
cargo test -p tf-app --test outils -- figure rayon ellipse virgule deux_clics cercle
cargo test -p tf-app --test volume -- figure
cargo run --release -p tf-ops --example figures
cargo run --release -p tf-app -- ../titisite/public/codex --capture cercle.png --trace "cercle 0,0" --curseur 720,250
cargo run --release -p tf-app -- ../titisite/public/codex --capture tour.png --volume "haut -9 polygone cotes=6 0,0 9,0 12"
```

Le cercle et le polygone de SketchUp, les esquisses de Revit, pour TOUS les
tracés : R fait le tour de cinq modes — par points, en rectangle, en
ellipse, en cercle, en polygone régulier — pour le mur, la dalle, le toit et
le volume. Un mur en cercle est une tour ronde, une dalle en ellipse le sol
d'une arène, un volume en hexagone une tour à pans.

**Une figure est une liste de CASES, pas de sommets.** Le générateur
(`tf-ops/src/figure.rs`) range la figure rangée par rangée, en entiers, puis
en tire le POLYGONE RECTILIGNE qui la borde, marche par marche
(`polygone_des_rangees`). Ce polygone est ce que le mur et la dalle
reçoivent, et deux propriétés en sortent par construction — `verifier`
(`tests/figure.rs`) les exige de chaque figure de chaque test :

- la dalle posée dessus redonne EXACTEMENT les cases de la figure : la
  règle de la dalle (intérieur rationnel exact, plus le contour) retombe
  sur elles ;
- l'anneau fermé d'un mur d'une case est exactement le BORD de la figure en
  8-voisinage : une tour ronde n'a ni trou ni case de trop.

Au plus quatre sommets par rangée ; des POINTES sont permises — une arène
plate de trois rangées garde les deux cases de ses flancs.

**Pourquoi pas des sommets sur la courbe.** C'est la manière évidente, et
elle se trompe. Mesuré (une transcription Python : 64 sommets arrondis sur
le cercle, rendus par la règle de la dalle) : **1 360 cases d'écart** au
disque de WorldEdit, cumulées du rayon 2 au rayon 48 — 12 sur 349 au rayon
10, 24 au rayon 24, 84 au rayon 46 —, et le double sur l'anneau d'un mur.
Une tour qui ne tombe pas sur le cercle que tout le monde connaît se voit
dès la première.

| Figure | Ses cases | Ses clics |
|---|---|---|
| cercle | le disque de WorldEdit, `dx² + dz² ≤ r² + r` | le centre, puis un point de l'anneau ; le rayon est la distance ARRONDIE (`rayon_arrondi`), donc le point cliqué est sur l'anneau. Ou un rayon tapé |
| ellipse | le cylindre de l'outil Forme : le centre de la case dans l'ellipse inscrite à la boîte, en entiers croisés ; carrée d'un côté impair, c'est le cercle | deux coins de sa boîte, ou « 21,15 » (« 21 » : un cercle) |
| polygone | 3 à 64 côtés, sommets à `r` du centre, tournés de `pas × 90/n` degrés ; une case est dedans si son centre l'est, jugé en rationnels exacts | le centre, puis un sommet : l'orientation la plus proche de la souris parmi les SYMÉTRIQUES — en nombre pair de côtés, un sommet ou un côté face à l'axe, jamais entre les deux. Sans direction, un côté face au nord. Ou un rayon tapé |

Le polygone tourne avec la trigonométrie FIGÉE d'`axe.rs`, jamais un
`f64::sin` : deux machines poseraient deux tours. Une figure ne dépend pas
de l'endroit — décalée jusqu'au bord du monde, elle est la même.

**Ses bornes.** Plus de 1 001 blocs de large — une arène de mille blocs —,
la figure se refuse en NOMMANT sa largeur (`Refus::FigureTropGrande`), dans
la fiche avant le clic. La plus grande tient dans un élément (`POINTS_MAX`,
4 096 sommets) : le pire cas est le losange de rayon 500, 4 000 sommets.

**Ce qu'elle coûte.** L'aperçu la recalcule à chaque image tant que la
souris bouge, sans mémo (`examples/figures.rs`, meilleur de sept) :

| Figure | Sommets | Cases | Temps |
|---|---:|---:|---:|
| cercle, rayon 8 | 36 | 225 | 0,001 ms |
| cercle, rayon 500 | 2 348 | 786 997 | 0,037 ms |
| ellipse 1 001 × 1 001 | 2 348 | 786 997 | 0,044 ms |
| ellipse 1 001 × 3 | 10 | 2 495 | < 0,001 ms |
| polygone de 64 côtés, rayon 500 | 2 340 | 784 121 | 0,247 ms |
| losange, rayon 500 | 4 000 | 501 001 | 0,083 ms |
| triangle, rayon 500 | 1 733 | 325 195 | 0,064 ms |

Un quart de milliseconde au pire, pour la plus grande figure permise : un
mémo n'aurait rien à gagner, et il aurait une clé à tenir juste.

**Dans la coque** (`ModeDeTrace`, `gestes.rs`). Le premier point est un
centre ou un coin, le second fait la figure ; Entrée vaut le clic vers la
souris, et ce qu'on tape est un rayon ou deux dimensions
(`ModeDeTrace::grandeur`). La fiche mesure la figure (`mesure_de_figure`)
et dit son refus AVANT le clic (`Etat::figure_en_cours`) ; la barre d'état
dit ses deux clics (`Etat::legende`) ; une polyligne commencée ne se jette
pas en changeant de mode ; une face de volume rouverte revient à son PREMIER
point, pas à des sommets qu'on n'a pas cliqués. L'aperçu trace la figure au
pied et en haut du mur, puis le rayon (centre → souris) ou, pâle, la boîte
de l'ellipse ; les poteaux du mur seulement jusqu'à quatre sommets, le
filaire du toit seulement pour un rectangle.

- **Croisé au moteur.** Pour le mur, la dalle et le toit, en ellipse, en
  cercle et en polygone, ce que le second point envoie est la figure du
  générateur, et le rendu du MOTEUR est la figure colonne pour colonne pour
  la dalle, son bord en 8-voisinage pour le mur d'une case, une surface qui
  la couvre pour le toit (`chaque_figure_part_au_second_point_telle_que_le_generateur_la_rend`).
- **Mutations : 98 au premier tour, 26 survivantes ; 32 au second — les
  survivantes, plus le code qu'elles ont fait changer —, deux survivantes :
  l'équivalente, et la case visée d'une POLYLIGNE, que rien ne vérifiait.
  Le test qu'elle a fait écrire tue aussi trois voisines — l'élastique tracé
  sur le dernier point, la fermeture dès deux points, les côtés en
  élastique.** Côté moteur, elles désignaient surtout du code qui ne
  pouvait pas se tromper, retiré : la réduction modulo un tour dans
  `sommet` (ses appelants la font, et la rotation se réduit d'elle-même),
  la garde des petits polygones dans `simplifier`, et les branches des
  flancs dans `polygone_des_rangees`, devenu sans branche — la marche passe
  à l'aplomb du bout de la plus COURTE des deux rangées, et les coins qui
  retombent sur le point d'avant partent au dédoublonnage. La fin d'une
  rangée d'ellipse est maintenant le reflet de son début : symétrique par
  construction. Côté coque, des jonctions qu'aucun test ne traversait : R
  pendant le pousser-tirer d'une face de figure ; la saisie d'un rayon
  refusé, qu'on oublie — sinon « 600 » deviendrait « 6005 » au chiffre
  suivant — sans que rien le vérifie ; l'aperçu d'une figure de dalle, dont
  le rayon, la boîte pâle et la case visée pouvaient disparaître en silence
  — il se compare maintenant trait pour trait, et y a perdu un segment de
  longueur nulle sur une figure d'un point et huit traits de trop sur la
  case visée, une boîte APLATIE qui traçait chaque côté deux fois et quatre
  montants de rien. La figure en cours ne se lit plus que sur UN point posé
  (`premier_point_de_figure`) : avec plusieurs — la face fermée d'un volume
  —, il n'y en a pas. Une survivante du premier tour n'en était une que
  pour sa sélection de tests : elle ne lançait que ceux des outils, et ceux
  du volume la tuaient. L'équivalente : `(sx − m) / 2` au lieu de
  `(sx − 1 − m) / 2` pour le début d'une rangée d'ellipse — `sx − 1 − m`
  est pair et positif, donc lui ajouter un avant de diviser par deux ne
  change pas le quotient.
- **Vu.** Une capture par figure : le mur en cercle sur le toit du build de
  démonstration, la dalle en ellipse en vue en plan — le contour en marches
  et la boîte pâle —, la tour hexagonale tirée en volume. C'est en
  regardant la dalle en plan que la barre d'état a été prise à dire
  « sommet » pendant une ellipse : elle dit maintenant les deux clics.
- **Pas encore** : un mur à ossature tracé en figure porte un poteau à
  CHAQUE sommet, donc à chaque marche — les poteaux se calculent par
  sommet au rendu, et les espacer sur une courbe demande que l'élément SACHE
  qu'il en est une, donc une version de plus du document ; le filaire du
  toit ne se montre que pour un rectangle ; l'orientation du polygone est
  arrondie aux orientations symétriques, par choix.

### L'arc : un mur qui suit la courbe, une surface qui prend la part de tarte

```bash
cargo test -p tf-ops --test figure -- arc secteur direction demi_cercle
cargo test -p tf-app --test gestes -- arc figure mode_de_trace
cargo test -p tf-app --test outils -- arc figure r_fait_le_tour
cargo test -p tf-app --test volume -- arc figure
cargo run --release -p tf-ops --example figures
cargo run --release -p tf-app -- ../titisite/public/codex --capture arc.png --vue plan --niveaux "Toit:1*" --trace "arc angle=120 50,70" --curseur 520,500
cargo run --release -p tf-app -- ../titisite/public/codex --capture secteur.png --vue plan --niveaux "Toit:1*" --outil dalle --trace "arc angle=270 50,70" --curseur 520,500
cargo run --release -p tf-app -- ../titisite/public/codex --capture abside.png --volume "haut -9 arc angle=180 0,0 0,-9 6"
```

L'arc de SketchUp, et la figure qu'un bâtisseur de Minecraft demande juste
après le cercle : une abside, une tour d'angle arrondie, un rempart qui
tourne. R le propose après le polygone — le centre, puis le MILIEU de
l'arc —, et la fiche règle son angle, de 1 à 359° (180° au départ).

**Une ligne le suit, une surface le remplit.** Le mur suit l'arc, OUVERT ;
la dalle, le toit et la face d'un volume en prennent le SECTEUR, la part de
tarte fermée par le centre. Une seule question en décide
(`ModeDeTrace::fermee`) : l'état n'envoie pas de mur fermé, et l'aperçu ne
trace pas de corde. L'arc est la seule figure ouverte.

**Un arc est une liste de CASES, lui aussi.** `figure::arc` prend l'anneau
du cercle — les cases du disque de WorldEdit qui touchent le dehors, celles
que pose un mur en cercle —, en garde celles dont le centre est dans
l'angle, bords compris, et les rend en polyligne ouverte : son premier
bout, chaque case où l'anneau tourne, son dernier bout. Un mur d'une case
posé dessus couvre exactement ces cases, chacune une fois (`verifier_arc`),
croisé à une définition en flottants pour 8 rayons, 8 directions et 14
angles ; deux arcs complémentaires refont l'anneau entier et ne partagent
que leurs deux bords.

**Huit directions, pas une de plus.** L'arc se tourne vers l'axe ou la
diagonale la plus proche de la souris (`huitieme_le_plus_proche`) : ce sont
les seules où le disque, donc l'arc, est SYMÉTRIQUE, et son milieu y tombe
toujours sur une case de l'anneau — un arc n'est jamais vide, même d'un
degré. Choisir la plus proche ne demande pas un sinus : la frontière est à
22,5°, `tan(22,5°) = √2 − 1`, donc `|dz| < tan(22,5°) · |dx|` s'écrit
`dz² + 2 |dx| |dz| < dx²`, et aucun couple d'entiers ne tombe dessus.
Croisé à `atan2` sur un carré de 81 × 81, et jusqu'aux bouts des entiers ;
une direction se compte modulo un tour, sans boucle ni débordement.

**Le secteur, exact là où il peut l'être.** Tourné vers un axe, c'est le
disque coupé par deux demi-droites — `x ≥ |z| · cot(angle / 2)` vers
l'est —, des rangées d'un tenant que `polygone_des_rangees` borde, puis
tournées : exact pour tout angle, case par case. Vers une diagonale, aucune
rangée ne tient d'un tenant au-delà de 270°, et border l'encoche marche par
marche dépasserait les sommets d'un élément : c'est l'arc et ses deux
RAYONS. Un segment qui passe pile par un coin de case y fait son pas en x
d'abord, compté depuis le point d'où il part (`trace::ligne_sol`) ; le sens
du tour est choisi pour que les DEUX rayons tombent vers l'intérieur. Un
rayon est alors le reflet de l'autre, et le quart, la moitié et les trois
quarts du disque sont exacts dans les quatre diagonales. Un arc d'une seule
case n'a qu'un rayon, et cette case est SUR la diagonale : sa marche depuis
le centre tourne à chaque case, donc ses cases sont ses sommets, et le côté
qui referme le polygone la retrace depuis la case — les deux marches, qui
se reflètent.

**Ce qu'il coûte.** Recalculé à chaque image tant que la souris bouge, sans
mémo (`examples/figures.rs`, meilleur de sept, rayon 500 — le plus grand
permis) :

| Figure | Sommets | Cases | Temps |
|---|---:|---:|---:|
| arc de 180° vers le nord | 1 176 | 2 001 | 0,068 ms |
| arc de 359° vers une diagonale | 2 335 | 3 987 | 0,076 ms |
| secteur de 270° vers l'est | 3 172 | 590 601 | 0,048 ms |
| secteur de 300° vers l'est | 3 080 | 655 829 | 0,048 ms |
| secteur de 90° vers une diagonale | 590 | 197 250 | 0,062 ms |
| secteur de 359° vers une diagonale | 2 336 | 785 176 | 0,094 ms |

Mesuré pendant qu'une autre compilation occupait la machine : ce sont des
majorants. Moins d'un dixième de milliseconde partout ; le plus lourd en
sommets est le secteur de 270° tourné vers un axe — l'encoche y borde ses
rangées marche par marche —, 3 172 sur les 4 096 d'un élément.

**Dans la coque.** `ModeDeTrace::Arc` suit le polygone dans le tour de R ;
`ReglageFigure` porte ce qui ne se clique pas — les côtés, l'angle, et si
l'outil trace une LIGNE (le mur) —, rempli par `Etat::reglage_de_figure`.
Un rayon tapé tourne l'arc vers la souris, au nord sans elle. La fiche dit
« arc de 120° : rayon 12 » avec le mur, « secteur de 120° » avec une
surface, l'angle ramené comme le générateur le ramène.

- **Croisé au moteur.** Deux points envoient la figure du générateur, pour
  chacun des 1 089 seconds points d'un carré de 33 blocs et quatre angles,
  et la case cliquée est dans le trait du mur, dans la face de la dalle.
  L'arc d'un mur part `ferme: false`, sans la case de sa corde ; la dalle
  couvre exactement le secteur, le toit au moins ; la face d'un volume est
  le secteur, et trois couches en font trois fois les cases.
- **Mutations : 74 au premier tour, 5 survivantes ; 5 au second, sur le
  code final — une survivante, équivalente.** La première survivante
  désignait du code qui ne pouvait pas se tromper : le secteur d'un arc
  d'une case traçait ses DEUX marches, alors que le côté qui referme le
  polygone retrace déjà la seconde ; retirée, et avec elle le `simplifier`
  et les sommets de cette marche, qui n'en a aucun d'inutile. Le même tour
  a retiré, sans attendre une survivante, ce qu'aucune mutation ne
  pouvait distinguer : la réduction modulo huit de la direction, deux fois
  (la rotation se réduit d'elle-même — `la_direction_se_compte_modulo_un_tour`
  le tient jusqu'à `u32::MAX`), le produit vérifié du choix de direction
  (`b (2a + b)` tient sous 3 · 2¹²⁶ quand `a` et `b` valent au plus 2⁶³)
  et la boucle de `tourner`, devenue un `match`. Le second tour visait ce
  que le premier ne pouvait pas : rendre l'arc case par case au lieu de
  ses sommets, garder les sommets de trop d'un secteur en diagonale —
  tous deux tués par un test neuf, qui refuse un sommet qui prolonge le
  côté d'avant. Quatre équivalentes, chacune écrite dans le code à
  l'endroit qu'elle désigne : partir de la case plutôt que du centre pour
  la marche d'un arc d'une case (le côté qui referme trace l'autre) ;
  `x · z ≥ 0` au lieu de `> 0` pour le sens du tour (un bout sur un axe
  n'a pas de coin à départager) ; `≤` au lieu de `<` dans le choix de
  direction (√2 est irrationnel, aucun point entier ne tombe sur la
  frontière) ; `< 180` au lieu de `≤ 180` (à 180° pile, les deux formes
  disent le même demi-plan fermé). Côté coque, 24 mutants sur 74, tous
  tués.
- **Vu.** En plan, le mur en arc de 120° tourné vers le sud-est, rayon 16 :
  un escalier OUVERT d'un peu au nord de l'est à un peu à l'ouest du sud,
  sans corde, l'élastique du centre à la souris, et la fiche qui dit
  « arc de 120° : rayon 16 ». Avec la dalle, au même endroit et à 270° :
  le disque moins son quart nord-ouest, ses deux rayons droits sur l'axe
  nord et l'axe ouest, « secteur de 270° : rayon 16 ». L'abside : un
  demi-disque de rayon 9 sur la face du dessus, tiré de six couches —
  936 cases à poser, six fois les 156 du demi-disque, le diamètre compris.
- **Pas encore** : un mur à ossature en arc porte un poteau à chaque
  marche, comme en cercle ; l'arc « par trois points » de SketchUp — deux
  bouts et la flèche — n'aurait ni son centre sur une case ni son milieu
  sur l'une des huit directions, donc plus de symétrie : ici, on trace le
  centre et le milieu.

### La dernière distance : le double-clic de SketchUp

```bash
cargo test -p tf-app --test volume -- derniere
```

Le double-clic du pousser-tirer de SketchUp : la face suivante reçoit la
distance de la précédente sans qu'on la mesure de nouveau. Ici, sur une face
FERMÉE qui n'a pas encore bougé, un clic sans bouger, ou Entrée, envoie
exactement ce qu'enverrait la même distance — croisé, commande pour
commande, à une face neuve poussée de la même valeur (`ce_qui_part`) —, le
long de la normale de SA face : trois couches tirées sur le sol en tirent
trois vers l'est sur un mur, deux poussées en creusent deux ailleurs. Le
sens est celui de la distance retenue : une souris qui n'a pas bougé n'en
a donné aucun.

- **Ce qui la retient.** `Volume::derniere`, posée par `poser_volume` quand
  une commande PART, symétrie comprise. Un refus du générateur (« sort du
  monde ») laisse la face en main et la dernière telle quelle ; un réglage
  de symétrie qui ne tient pas — que seul `--symetrie` peut poser, la fiche
  les refuse — ne fait rien partir non plus. Une distance tapée la
  remplace ; Échap, l'Édition et un autre outil la gardent, comme le
  réglage.
- **Ce qui ne la refait pas.** Le relâchement du clic qui FERME la face :
  sans cette garde, fermer une face l'enverrait aussitôt. `relacher_volume`
  ne part qu'avec des couches que la souris a tirées.
- **Ce qui le dit.** La phrase de la face fermée et le texte de la fiche
  finissent par « un clic sans bouger, ou Entrée : la dernière distance,
  tirée de 3 couche(s) » ; le message de pose ajoute « — la dernière
  distance ». Le bouton de la fiche devient « Refaire la dernière
  distance », et s'éteint quand il n'y a rien à refaire — décidé dans
  l'état (`Etat::bouton_de_pose`), testé sans écran : l'interface ne fait
  que l'afficher.
- **Mutations : 17, toutes tuées** — jamais refaite, la dernière qui
  l'emporterait sur le geste, rien retenu, retenu malgré la symétrie qui
  refuse, retenu sans son signe, le rappel sans dernière, son sens
  inversé, sa distance signée, le rappel absent de la fermeture ou de la
  fiche, le relâchement qui refait, le bouton (l'immobilité inversée,
  refaire même tirée, toujours allumé), le message sans sa fin. La
  symétrie qui refuse a son cas à elle : c'est le seul refus qui tombe
  APRÈS la construction de la commande, donc le seul qui distingue « la
  distance qui part » de « la distance qu'on allait envoyer ».

### Suivre : le profil le long du tracé

```bash
cargo test -p tf-ops --test suivre
cargo test -p tf-ops --test suivre -- departager --nocapture
cargo test -p tf-app --test outils -- suivre bande virage
cargo run --release -p tf-ops --example suivre
```

Le *Suivez-moi* de SketchUp. La sélection est le PROFIL — une tranche
dessinée en travers du chemin : un mur et son chemin de ronde, des gradins,
un fossé et son talus —, balayé le long d'une DIRECTRICE horizontale :
polyligne ouverte ou fermée, cercle, arc, ellipse. Chaque colonne de la
bande prend la colonne du profil qui est à SA distance signée du tracé — à
droite du sens de marche, au dehors d'une courbe —, à la même hauteur ; les
états tournent du quart qui mène la normale du profil à celle de la
colonne, et les coffres se répètent avec leur case. Un coin de polyligne
qui tourne d'au plus 120° se prolonge en ONGLET, le coin carré d'un
rempart ; plus serré, l'onglet ferait une pointe de plus de deux fois la
largeur, et le coin s'ARRONDIT autour du sommet. Les bouts d'un tracé
ouvert sont francs : au-delà, rien. Un profil dont aucune colonne PLEINE
n'est le long du tracé est refusé (`HORS_DU_TRACE`) — son air ne compte
pas, il ne se pose pas.

**Ce qu'il coûte.** Une muraille n'écrit que son tour ; la question était
de savoir si elle payait la ville qu'elle entoure. Elle la payait : la
jonction décompressait chaque chunk de la sélection pour y chercher ce
qu'elle aurait à poser. Le monde : 4 × 4 régions de terrain, le profil
sept blocs sur dix, en or dans la pierre pour que chaque case de la bande
s'écrive vraiment.

| scénario | temps | pointe | chunks décodés | chunks écrits | blocs de la bande |
|---|---:|---:|---:|---:|---:|
| muraille carrée de 1 800 | 475 → **176** ms | 228 → **96** Mo | 12 769 → **448** | 448 | 503 930 |
| muraille en diagonale de 1 800 | 483 → **139** ms | 199 → **82** Mo | 12 769 → **337** | 337 | 125 960 |
| tour ronde de rayon 500 | 171 → **89** ms | 75 → **45** Mo | 4 096 → **339** | 339 | 219 370 |

Après : médiane de trois (`--repeat=3`), machine au repos, la pointe de la
dernière exécution ; avant : une exécution, sur le code d'avant `plan::Visee`.
Chaque chunk décodé est maintenant un chunk écrit. La diagonale pose moins
de blocs que les deux autres : son profil est couché le long de x, en
travers d'un tracé à 45°, et ses sept colonnes n'y font que cinq blocs de
large — c'est la largeur qui est gardée, pas un compte de cases.

Trois changements, chacun nécessaire : les colonnes de la bande se
COMPTENT rangée par rangée sur le seul tracé et se refusent au-delà de
`COLONNES_MAX` (2²⁶) AVANT d'être regardées (`Champ::tuiles`) — un profil
posé loin du tracé, ou un tracé à travers le monde, ne fait pas balayer des
milliards de colonnes ; elles se posent une RÉGION à la fois
(`Champ::bande_dans`, par tuiles de 512) ; et chaque collage PROMET ses
chunks à la jonction (`plan::Visee`), qui ne décode qu'eux. La mémoire ne
suit plus la longueur du tracé : elle tient une région.

**La distance, en entiers.** À une polyligne, la distance perpendiculaire
au tronçon le plus proche, ou au sommet pour un coin arrondi, arrondie au
bloc (`Distance` : il n'y a jamais de demi-bloc à départager) ; à un
cercle, celle de la révolution ; à un arc, la même, coupée là où s'arrête
le mur de l'arc ; à une ellipse, la plus petite couche — l'ellipse de sa
boîte élargie — qui contient la case, la couche zéro étant la figure. Le
plus proche se choisit à la distance EXACTE : départager sur l'arrondi
changeait de côté **21 858 cases sur 909 298**, sur 155 polylignes tirées
au hasard de 200 (le piège est dans `CLAUDE.md`). Une référence en
flottants, écrite autrement, le croise sur 200 polylignes
(`la_distance_a_une_polyligne_est_celle_des_flottants`), et la bande d'une
tuile est la recherche directe, case par case
(`la_bande_est_exactement_la_recherche_directe`).

**Dans la coque.** L'outil « Suivre » (Ctrl+S) est dans le groupe de
Tirer, Déplacer, Extruder et Volume. Le tracé se clique sur le plan, par
points ou en figure (R) ; reprendre le dernier point, ou Entrée, le finit
OUVERT, reprendre le premier le FERME. Pendant le tracé, la vue borde en
bleu la BANDE que le profil balaiera (`scene::bords_de_bande`), et la fiche
dit son écart de chaque côté et le tracé tel qu'il partira, écrit comme
`--suivre` le lit. La bande est celle des colonnes de la sélection — AU
PLUS, la vraie la contient —, gardée tant que ni le tracé ni la sélection
ne changent (`Etat::bande_de`) et plafonnée à `ECARTS_APERCU` distances :
au-delà, elle ne se mesure pas et le tracé part quand même, le moteur
comptera. Un profil que le tracé ne longe pas se refuse AVANT d'envoyer,
avec les mots du moteur, et le tracé reste pour être prolongé. Un polygone
part par ses SOMMETS (`figure::sommets_du_polygone`) — une tour octogonale
a huit pans droits, pas des marches —, le cercle, l'arc et l'ellipse par
leur courbe exacte (`gestes::directrice`) ; l'aperçu d'un arc reste
ouvert, comme celui d'un mur. Le profil part sous sa FORME, les cases d'une
sélection libre comprises ; une seule opération, répétée en symétrie.

- **Croisé au moteur.** Pour huit tracés — un rempart qui tourne des deux
  côtés, un virage de 135°, un pentagone en biais et une enceinte carrée
  fermés, un cercle, deux arcs, une ellipse — et chaque écart, le bord
  dessiné ne passe que sur des cases que `Champ::ecart` met à un bloc près
  de cet écart, et chaque case qu'il y met EXACTEMENT est à moins de trois
  quarts de bloc du bord ; une bande ouverte ferme ses deux bouts d'un
  trait, une boucle n'en a aucun
  (`les_bords_de_la_bande_sont_ceux_du_champ_du_moteur`). Le second sens ne
  vaut que du côté où chaque coin s'ouvre d'au moins 90° : dans un coin
  plus aigu, la distance ne croît le long de la bissectrice qu'au sinus du
  demi-angle, et une case de la couche peut être à plus d'un bloc de sa
  ligne — la ligne, elle, reste juste. À l'intérieur d'un virage serré, le
  coin des bords tombe sur la bissectrice, au bout du tronçon le plus
  court (`a_l_interieur_d_un_virage_serre_le_coin_reste_au_bout_du_plus_court`).
- **Mutations : 55 au premier tour, 12 survivantes ; 16 au second, sur le
  code final — une survivante, équivalente.** Dix désignaient des trous de
  la coque, chacun fermé par un test : la longueur commencée qui restait
  après l'envoi, le comptage et la graine du projet, la FORME de la
  sélection (sa boîte pouvait partir à la place), le tracé en cours hors de
  Suivre — la vue s'en gardait elle-même, garde redondante retirée : la
  décision est dans l'état —, la souris sur le dernier point (un seul point
  n'est pas encore un tracé, ni une erreur à dire), l'aperçu à deux points,
  l'arc qui reste ouvert, le refus d'un polygone trop large, les traits de
  bout de la bande (deux pour un tracé ouvert ou un arc, aucun autour
  d'une boucle), le plafond de l'aperçu au plus juste. Une désignait du
  code qui ne pouvait pas se tromper : une source unique — un cercle, un
  arc, une ellipse — fabriquait une distance nulle pour prendre le chemin
  d'une polyligne ; elle n'en fabrique plus, la distance n'est lue que là
  où deux sources se disputent une case. Deux équivalentes, écrites dans le
  code : dans `Distance::avant`, comparer d'abord le bloc arrondi est une
  garde de coût — l'arrondi est monotone, les deux divisions diraient la
  même chose ; et faire passer une source unique par la carte plutôt que
  par le chemin direct ne change rien au résultat.
- **Assumé.** Sur un tronçon en biais, une couche n'a pas toujours un bloc
  d'épaisseur — à 45°, les distances valent `m / √2` et s'arrondissent en
  0, 1, 1, 2, 3, 4, 4… — : c'est la LARGEUR du profil qui est gardée, pas
  un compte de cases. Un bloc orienté du profil y regarde l'axe le plus
  proche : le jeu n'a pas d'escalier en biais. Les couches d'une ellipse
  sont exactes sur ses deux axes et un peu serrées entre les deux — 0,996
  bloc par couche pour une arène de 1,2 : 1, 0,94 à 2 : 1 : le vrai
  décalage d'une ellipse n'est pas une ellipse.
#### Un tracé qui monte : rampes et colimaçons

```bash
cargo test -p tf-ops --test suivre
cargo test -p tf-app --test outils -- suivre bords
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "30,-60,7,30,-58,9" --suivre "10,8 40,8@12 40,40@20"
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "26,-60,30,28,-60,30" --suivre "cercle 20,30 6 monte 8 tours 3 depuis est"
cargo run --release -p tf-ops --example suivre -- --repeat=3
```

Une directrice horizontale donne les DISTANCES, inchangées ;
`Directrice::Montante` y ajoute la HAUTEUR que le profil prend le long
d'elle. Chaque colonne de la bande se décale d'autant (`Ecart::y`), et rien
d'autre ne change : la bande, son plafond, ses tuiles et ses collages sont
ceux du tracé à plat.

- **Une rampe** : une hauteur par point d'une polyligne. Une colonne prend
  celle du tracé au pied de sa perpendiculaire, `ha + (hb − ha) · s / l2` —
  un rationnel arrondi au bloc, un demi pile vers le haut, sans racine : la
  longueur du tronçon n'y entre pas —, et un coin celle de son sommet. Un
  palier, c'est deux points de suite à la même hauteur. Croisée à des
  flottants sur deux cents polylignes et plus d'un million de cases : la
  distance, la normale ET la hauteur.
- **Un colimaçon** : autour d'un cercle, `pas` blocs par tour sur `tours`
  tours, depuis l'un des huit huitièmes ; le long d'un arc, d'un bout à
  l'autre. Une MARCHE par seuil, le j-ième à `j / pas` de l'étendue : des
  angles RATIONNELS — en demi-degrés, pour le bout d'un arc d'angle impair —
  tournés par la table figée d'`axe.rs`, et la marche d'une colonne se lit
  par produits vectoriels, en entiers, par dichotomie sur les seuils. Sur un
  seuil, la marche commence : un quart de tour tombe juste sur les cases
  d'un axe. Croisé à `atan2` sur six hélices, les cases trop près d'un seuil
  mises à part et tranchées par leur propre test. Chaque tour pose le profil
  une fois de plus, `pas` blocs plus haut.
- **Ce qui se recouvre.** Un profil plus haut que le pas fait se recouvrir
  ses tours : le plus haut l'emporte, sauf son AIR (posé « avec l'air »), qui
  ne tient jamais la place d'un bloc — la règle de la révolution, appliquée
  entre les tours. Un coffre posé sur la case d'un autre le REMPLACE : une
  case n'a qu'un coffre (`Arrivee::suivre`), et le compte rendu compte des
  coffres, pas des poses.
- **Ce qui sort.** Une région entière, sur toute la hauteur que le tracé
  monte et descend, doit se matérialiser — vérifié AVANT la première
  écriture : un colimaçon de 64 tours de 384 blocs se refuse sans rien
  écrire. Ce qui monte au-delà des sections que le chunk porte — la hauteur
  du monde, dans une vraie save — n'est pas écrit : rogné, pas refusé, comme
  un volume tiré vers le ciel.
- **Lire, écrire, refléter.** `0,0 10,0@4 20,0` — une hauteur s'écrit là où
  elle change, le premier point part de 0 —, `cercle 5,5 10 monte 8 tours 3
  depuis nord antihoraire` — un tour, l'est et le sens horaire sans eux. Le
  normaliseur refuse une montée à la VERTICALE (deux hauteurs au même
  point), une ellipse qui monte, un arc de plusieurs tours ou qui partirait
  d'ailleurs que de son bout ; une rampe toute plate redevient la polyligne
  qu'elle est. Un miroir RETOURNE le sens d'une hélice et envoie son départ
  sur son image : l'image monte en miroir, colonne pour colonne, au bit
  près.

Dans la coque : changer de couche entre deux clics (Page ↑ / Page ↓) fait
MONTER le tracé — chaque point garde la hauteur du plan à son clic
(`Polyligne::hauteurs`), et l'aperçu part de celle du premier ; la fiche
fait s'enrouler un cercle ou un arc (`MonteeDeSuivre` : pas, tours, sens),
depuis le point de l'anneau qu'on clique, un rayon tapé vers la souris. La
vue RELÈVE les bords de la bande par le champ du moteur
(`scene::bords_releves`) : chaque point à la hauteur de sa case, une rampe
d'un bout à l'autre, l'hélice d'un seul tenant — là où sa marche retombe,
le trait passe au tour suivant au lieu de redescendre.

Mesuré par la même commande que les trois tracés plats, à la suite :

| scénario | temps | pointe | chunks décodés | chunks écrits | blocs de la bande |
|---|---:|---:|---:|---:|---:|
| muraille carrée de 1 800 | 165 ms | 96 Mo | 448 | 448 | 503 930 |
| muraille en diagonale de 1 800 | 133 ms | 82 Mo | 337 | 337 | 125 960 |
| tour ronde de rayon 500 | 88 ms | 53 Mo | 339 | 339 | 219 370 |
| colimaçon de rayon 40, 4 tours de 24 | 40 ms | 33 Mo | 20 | 20 | 70 330 |
| rampe en diagonale de 1 800, 60 blocs de montée | 159 ms | 96 Mo | 337 | 337 | 126 030 |

Médiane de trois (`--repeat=3`), machine au repos, la pointe de la dernière
exécution. Les trois tracés plats décodent les mêmes chunks et posent les
mêmes blocs que la mesure du tableau d'avant, à des temps dans le bruit
(sous 25 %) : la hauteur ne coûte rien à qui ne monte pas. La rampe décode
EXACTEMENT les chunks de la muraille plate de même tracé — monter n'élargit
pas la bande — et coûte 20 % de plus : l'arrivée d'une région porte toute la
hauteur que le tracé y monte, dix-sept blocs de plus par région. Le
colimaçon pose ses quatre tours en vingt chunks.

- **Mutations** : 66 mutants sur le champ (rampe, hélice), l'opération, la lecture, le
  normaliseur, le reflet, la coque et l'aperçu. Cinq ont survécu à la première
  passe, et chacun a donné un test : l'air POSÉ entre deux tours (il ne se
  pose qu'« avec l'air », que le premier test n'activait pas), le compte des
  coffres remplacés, une rampe qui DESCEND (l'arrivée part de la plus basse
  hauteur de la région, sans quoi une case sort du tableau), l'aperçu d'un
  cercle qui s'enroule, et les bouts d'un arc — dont le trait de fermeture
  retombait au pied : un vrai défaut, corrigé par le point couvert le plus
  proche. Six relancés, tous tués. Un équivalent, écrit dans le code : la
  coupure des demi-tours de `Spirale::marche` ne se voit pas à travers sa
  dichotomie, qui ne compare que des directions à moins d'un demi-tour.
- **Pas encore** : une ellipse qui monte ; une rampe dont la hauteur suit
  une courbe (elle est linéaire par tronçon) ; une spline.

### L'orbite et la couche : tourner autour d'un point, monter d'un bloc

```bash
cargo test -p tf-render --test controles
cargo test -p tf-app --test orbite --test couche
cargo run --release -p tf-app -- ../titisite/public/codex --capture orbite.png --vue "orbite 60" --curseur 720,250
cargo run --release -p tf-app -- ../titisite/public/codex --capture couche.png --vue "couche -90" --curseur 720,250
```

**L'orbite** est le second pilotage de la vue 3D, et il se CHOISIT : F7, le
bouton du rail, *Vue › Orbite autour du point visé*, ou un double-clic de
molette. Le point que la souris désigne — le centre du bloc visé, ou le
point du plan de référence où le rayon s'arrête — devient le point fixe ;
l'œil glisse jusqu'à le mettre au centre de l'image, à la distance qui les
séparait, SANS tourner le regard : une rotation vers lui aurait pu passer
la verticale. Ensuite la souris seule : la molette enfoncée tourne autour —
le regard tourne dans le même sens qu'en vol, c'est l'œil qui suit —, avec
Maj elle glisse au pixel près (le point qu'on regardait suit la main),
roulée elle approche d'un facteur par cran, de 1,5 à 2 048 blocs. Le
clavier ne vole plus, et le dit. Un double-clic de molette prend un autre
point ; F7 rend le vol, l'œil là où l'orbite l'a mené. Une croix blanche
marque le pivot, de taille proportionnelle à la distance.

- **La vue est la conséquence de l'orbite.** `Orbite` ne porte que le pivot
  et la distance ; le cap et la pente restent ceux de la `Vue`, et chaque
  geste RECALCULE l'œil depuis le pivot (`Orbite::vue`) — glisser compris :
  sinon le premier geste suivant ferait sauter l'œil. Tout ce qui lit une
  `Vue` — l'image, la visée, la résidence — n'a rien à savoir d'elle. Une
  vue enregistrée retient l'orbite (format 3, qui relit les deux
  précédents) et refuse au relire un œil qui n'est pas EXACTEMENT derrière
  son pivot, ou une distance hors bornes : ni l'un ni l'autre ne sort d'un
  geste.
- **Le plan et l'élévation ont leur propre caméra** : F7 y est refusé en le
  disant, le double-clic n'y fait rien, et une orbite prise avant les
  traverse intacte. Un cadrage — l'ouverture d'un monde, le navigateur qui
  montre un élément — tourne autour de ce qu'il cadre (`Etat::regarder`) :
  on ne garde pas un pivot sur ce qu'on ne regarde plus.
- Le double-clic se reconnaît à son temps (450 ms) et à sa place (6 px),
  bornes comprises ; trois pressions rapides n'en font qu'un
  (`gestes::DoubleClic`, pur).

**La couche** — celle de Litematica : Page ↑ et Page ↓ montent et
descendent le plan de référence d'un bloc, touche tenue comprise, et la vue
3D se COUPE au-dessus, un bloc et demi plus haut — changer de couche, c'est
vouloir voir l'intérieur à cette hauteur. Le plan s'allume s'il dormait ; un
niveau qui porte la nouvelle hauteur redevient l'actif ; aux bornes du
monde, la phrase le dit. En plan, l'image passe d'une couche à l'autre ; en
élévation, la ligne du niveau monte. F8 coupe ou découvre la vue 3D, et
allume le plan là où on l'avait laissé. Deux boutons de plus en bas du
rail — l'orbite et la coupe — que la mesure du rail compte d'elle-même :
`le_rail_ne_se_chevauche_jamais` le tient jusqu'à 480 points de haut.

- **Mutations** : 48 mutants sur l'orbite, la couche, le double-clic, les
  vues enregistrées et la croix du pivot — tous tués.

---

### Deux modes nettement séparés, l'habit d'Axiom, les icônes des blocs

```bash
cargo test -p tf-app --test habit --test interface --test outils --test gestes --test melange
cargo test -p tf-assets --test vignette
cargo run --release -p tf-app -- <assets> --capture monde.png
cargo run --release -p tf-app -- <assets> --capture dessin.png --mode dessin
cargo run --release -p tf-assets --example vignettes -- ../titisite/public/codex planche.png
```

La consigne : « fais bien la séparation entre le mode Axiom et le mode dessin
SketchUp », « prends en base le visuel d'Axiom », et deux vidéos de
générateurs de sentiers et de terrains « pour ajouter des choses et améliorer
le visuel ».

- **Le MONDE et le DESSIN.** Chaque outil a SON mode (`Outil::mode`) : dix-sept
  au Monde (poser, casser, déplacer, extruder, les quatre peintres, le
  terrain, forme, texte, chemin, coller, tampon, symétrie), dix au Dessin
  (tirer, volume, suivre, mur, dalle, ouverture, toit, composant, mètre,
  note). Le prendre fait passer dans son mode ; chaque mode retrouve ce qu'il
  avait en main, les points d'un tracé compris ; le rail, l'inspecteur et
  l'accent de l'écran suivent. `outil_en_main` remplace vingt-cinq tests
  `mode == Conception && outil == X`.
- **L'Ardoise, thème par défaut** : gris neutres, contrôles de 21 points,
  titres de section en bandeau ; Graphite et Nuit restent au menu. Un accent
  PAR MODE dans chaque thème, tous à 4,5:1 sur le fond composé.
- **Les icônes des blocs** (`tf_assets::vignette`) : **2 447 icônes du pack du
  serveur en 270 ms** au meilleur de 3, dans un fil à elles, pour **10,0 Mo** ;
  l'atlas complet qu'elles lisent (2 207 couches de 32 px, 9,0 Mo, bâti en
  158 ms pour la couleur des blocs) part avec le fil. Sur 2 560 blocs, 113
  n'ont rien à dessiner (l'air, la fumée, ce que le pack ne texture pas).
- **La palette d'un mélange** (`melange.rs`) et les **interrupteurs** : les
  gestes des générateurs des vidéos — la molette règle un poids sans faire
  défiler l'inspecteur, un clic retire, « Assortir » propose le bloc le plus
  proche en OKLab de la couleur moyenne.

**Vingt-neuf tests décrivaient l'ancien modèle** (« un pinceau passe en
Conception ») : chacun a été repris pour tenir ce que le nouveau promet, sans
rien retirer. Neuf s'y ajoutent pour les deux modes (chaque mode retrouve son
outil, les points attendent l'autre mode, un geste tenu ne change pas de mode,
l'inspecteur ne montre que les sections du mode, l'aide nomme le mode de
l'outil, le style suit le mode), dix pour les icônes — sur un pack écrit à la
main : chaque face vue à sa place et à son ombrage, une dalle qui remplit son
icône, le cuboïde le plus proche devant, la teinte, la croix à plat, les bords
adoucis, un élément démesuré qui n'efface pas le reste, chaque texture dans
le sens du jeu —, six pour la palette, un pour l'interrupteur, trois pour la
table d'icônes de la coque.

**36 mutations ciblées, toutes tuées** — la mémoire de chaque mode, ce que
lâche un outil remplacé, les garde-fous d'Entrée et de Retour arrière,
l'ombrage, l'ordre de peinture, la teinte, la marge, le sens des textures
des icônes, les filtres et la moyenne PONDÉRÉE d'« Assortir », le style qui
suit le mode, la molette de la palette. Cinq avaient d'abord survécu ; les
tests renforcés pour les tuer ont trouvé un vrai défaut : le fond
transparaissait à l'arête de deux faces d'une icône (voir les pièges de
`CLAUDE.md`).

### Des fenêtres qu'on range, plusieurs vues, des favoris

```bash
cargo test -p tf-app --test disposition --test palettes --test vues_ouvertes --test interface
cargo test -p tf-render --test zone
cargo run --release -p tf-app -- <assets> --capture monde.png --taille 1400x900
cargo run --release -p tf-app -- <assets> --capture deux_vues.png --vue-de-plus plan --curseur 500,420
cargo run --release -p tf-app -- <assets> --capture blocs.png --fenetre catalogue --fenetre bloc-actif \
    --favoris "stone;oak_planks;glass" --palette "Sable:sand,sandstone,cut_sandstone" --bloc "oak_stairs[facing=east]"
```

La consigne : « base-toi un peu plus sur le HUD d'Axiom », « l'utilisateur
peut personnaliser les bandeaux », « plusieurs vues sur plusieurs fenêtres de
son PC », « mettre des blocs en favoris ».

- **Les fenêtres** (`disposition.rs`, par `egui_dock` 0.14 — la version
  qui suit egui 0.29) : seize fenêtres, une disposition par mode, gardée dans
  `disposition.json`. Celle d'Axiom par défaut : à 1 400 × 900, la vue garde
  **781 × 808** points, à 282 du bord gauche et 337 du droit (la capture
  l'imprime, vue par vue). Une rangée d'onglets qui déborde le DIT par une
  barre fine : sans elle, « Échanges » et « Nomenclature » sortaient du bord
  de la colonne de droite sans rien qui signale qu'elles existent.
- **Plusieurs vues dans la fenêtre** : chacune rendue dans SA zone, avec SA
  caméra — **une vue rendue dans une zone est, au pixel près, la même vue
  rendue seule dans une cible de la taille de la zone** (`tests/zone.rs`), et
  deux vues côte à côte gardent chacune leur caméra : une soumission par vue,
  parce que `write_buffer` ne s'exécute qu'à la soumission suivante. Mesuré
  sur la fixture (llvmpipe, qui ne vaut que pour les comptes) : deux vues,
  **6 appels de dessin** contre 3 pour une — le coût d'une vue est celui de
  la scène, rien de plus.
- **Sur un autre écran** : une vue détachée a sa fenêtre du système, sa
  surface sur le même appareil, le même format que la fenêtre de
  l'application — la scène n'a qu'un jeu de pipelines. **Non vérifié sur un
  vrai écran** : la session de travail n'en a pas, et rien ne s'y simule ; le
  code compile pour Windows et la coque partage tout avec la fenêtre
  principale, mais le premier essai réel reste à faire.
- **La souris rend active la vue qu'elle survole** — jamais un bouton enfoncé,
  ni pendant un tirage, une extrusion, une face de volume poussée, un lasso ou
  un trait : le rayon de l'autre vue viserait ailleurs. Chaque garde a son
  test.
- **La palette** : récents, favoris (256 au plus), 64 palettes nommées de 128
  blocs au plus, dans `palettes.txt` relu au bit près ou refusé entier ; le
  **catalogue** montre les **2 560 blocs** du pack du serveur en grille, sans
  dessiner ce qui n'est pas à l'écran ; le **bloc actif** règle les
  propriétés que le pack déclare, sur la clé canonique.
- **F5 sans niveau se centre sur ce que la souris désigne**, comme F6 : sous
  l'œil, le plan d'un bâtiment regardé de loin était une image vide — la
  capture d'une seconde vue en plan l'a montré.

**Vingt-deux tests de l'interface décrivaient l'ancien inspecteur** (un seul
panneau qui défile, un rail qui replie ses groupes) : chacun a été repris
pour tenir la même promesse dans la disposition en fenêtres — une demande met
sa fenêtre DEVANT, rouverte si on l'avait fermée ; les repères se placent
dans le cadre de la vue ; la grille montre chaque outil une fois, sans
chevauchement, du portable au grand écran. Cinq tests du rail sont devenus
quatre tests de la grille ; un test (« une note sous l'inspecteur ») a été
retiré : l'image ne passe plus sous les panneaux, son cas n'existe plus.
S'y ajoutent **12** tests de disposition, **9** de palettes, **18** de vues
ouvertes, **4** de zones de rendu, un de la colonne de la vue, un du champ
de bloc, et les gardes de changement de vue dans `etat`, `extruder` et
`volume`.

**72 mutations ciblées, toutes tuées** — chaque arm de `permise`, la
proportion de la colonne des outils, l'insertion « là où on la cherche »,
chaque garde de `montrer`, `fermer`, `accorder_vues`, l'assainissement et
chaque refus du décodeur ; les plafonds, doublons et refus des palettes ;
l'échange des regards, chaque garde de changement de vue, le bord droit de
`vue_sous` ; le rognage d'une zone, l'effacement de la première vue seule,
le rapport d'image de la zone. Une seule a d'abord survécu : la phrase du
champ de bloc, que le test ne croisait pas à un bloc connu qui a AUSSI des
propositions. Les ciseaux de la passe de rendu restent un mutant ÉQUIVALENT
assumé — la fenêtre d'affichage borne déjà les triangles, ils ne gardent
que les lignes au bord.

### Les blocs du serveur dans la liste, même sans son pack

```bash
cargo run --release -p tf-app --example engendrer_minefield -- ../titisite/public/codex crates/tf-app/src/minefield.txt
TF_PACK=../titisite/public/codex cargo test -p tf-app --test minefield
cargo test -p tf-app --test nuancier --test vues_ouvertes --test gestes
cargo run --release -p tf-app -- ../titisite/public/codex --capture chaises.png --catalogue "chaise"
```

La consigne : « rajoute les blocs minefield et leurs propriétés à la liste des
blocs — tu les trouveras sur mon site, dans le WorldEdit ».

- **La liste du site, embarquée** (`minefield.rs`) : le codex du site donne le
  blockstate de chaque bloc du serveur (`blockstates.json`) et son nom
  français et sa catégorie (`codex.json`) — ce que propose le sélecteur du
  WorldEdit du site. Engendrée : **1 678 blocs, 1 203 avec des propriétés,
  tous nommés**, en **243 870 octets** de texte relisible en revue. Ni
  texture ni modèle : rien de ce qui se dessine n'est copié.
- **Fusionnée au pack** (`Assets::noms`, `Assets::proprietes`) : le
  catalogue, le sélecteur et le Bloc actif voient les blocs du serveur même
  quand le pack ne les a pas ; un bloc que le pack déclare garde SES
  propriétés. Sur le codex d'essai, qui n'en porte que 221 sans état, les
  1 457 autres arrivent avec leurs propriétés.
- **La recherche lit le nom français**, plié — « chaise » trouve les six
  chaises du serveur, que leurs identifiants appellent `chair`.
- **Le catalogue se range en rayons**, comme le sélecteur du site : tous,
  Minecraft, Minefield, puis chaque catégorie de la plus fournie à la moins
  fournie (**730** blocs de Décoration).
- **Un bloc sans icône montre ses initiales** — « Banc avec pied en bois
  d'acacia » → « BP » — plutôt qu'une case vide : c'est ce qu'on voit sans le
  pack du serveur.

**55 mutations ciblées, toutes tuées** — chaque règle du fichier (barre
oblique, valeur négative, espace au bord, tabulation, propriété vide), chaque
refus du décodeur, l'ordre et les doublons, la première fiche qui gagne, le
rognage, la fusion qui garde le pack, la recherche pliée et chacun des trois
rangs du nom, le meilleur des deux rangs, les rayons, leur ordre et leur
plafond, les initiales et le cas où l'icône les remplace, les noms dans le
Bloc actif, « Sous le curseur » et les propositions. Quatre avaient d'abord
survécu, chacun faute d'un cas que personne n'avait écrit : une clé SANS
espace de noms (la règle du chemin la refusait déjà pour `minecraft:`), un
bloc d'un TROISIÈME espace de noms — un mod, ni du jeu ni du serveur —,
pour chacun des deux rayons, et un petit mot en majuscule (« De la chaux »).

### Lisser en formes : dalles, escaliers et quarts de bloc épousent la surface

```bash
cargo test -p tf-assets --test occupation --test pack
cargo test -p tf-ops --test lissage_formes
TF_PACK=../titisite/public/codex cargo test -p tf-ops --test lissage_formes
cargo test -p tf-app --test lissage_formes
cargo run --release -p tf-blocks --example deriver -- ../titisite/public/codex
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "4,-64,4,108,-10,108" --lisser-formes minecraft:stone --entier rayon=3 --pack ../titisite/public/codex --compter
cargo run --release -p tf-app -- ../titisite/public/codex --capture fiche.png --taille 1400x1700 --operation lisser-formes --fenetre operation
```

La consigne : « la commande smooth aurait un sélecteur des blocs de pierre à
utiliser — le bloc de pierre normal, mais on pourrait rajouter les escaliers,
les escaliers verticaux, les dalles et dalles verticales et les quarts de
bloc ».

- **L'occupation d'un état, en huitièmes** (`tf_assets::occupation`) : une case
  coupée en deux dans chaque sens ; un huitième est plein quand les cuboïdes
  du modèle, tournés comme la variante le dit, en couvrent au moins la
  moitié. DÉRIVÉE du pack, jamais écrite à la main : la dalle verticale
  (`vertical=true`, un modèle tourné de 90°), l'escalier vertical (trois
  colonnes pleines) et le quart de bloc du serveur s'y rangent comme
  l'escalier du jeu. La table des règles la porte pour chaque état déclaré
  (`Table::formes`), dans l'ordre du pack : dérivation **676 ms** au lieu de
  **630** (trois mesures alternées de chaque, `deriver`), dans le fil des
  règles, qu'aucune image ne paie.
- **Un angle négatif se lit** : le serveur écrit `"x": -90` (le prolongement
  nord du quart de bloc), que la lecture en entier non signé prenait pour
  zéro — le morceau se dessinait couché.
- **La famille se tire du nom de la matière** (`lissage_formes::famille`) :
  `stone` → `stone_slab`, `stone_stairs`, `minefield:stone_quarter_block` ;
  `stone_bricks` → `stone_brick_*` ; `oak_planks` → `oak_*`. Sur le codex du
  serveur, la pierre donne **21 formes** distinctes — une dalle, quatre dalles
  verticales, quatre escaliers droits, quatre escaliers verticaux, quatre
  quarts couchés, quatre debout. Ni surplomb (dalle du haut, escalier
  retourné), ni forme tournante d'escalier, ni `outer` que le pack déclare
  sans rien dessiner, ni `center_axis_*` que le codex dessine comme une arête
  : à occupation égale, le PREMIER déclaré gagne. Ce qui manque se dit.
- **La surface reste fractionnaire** : hauteurs en virgule fixe (4 096 par
  bloc), moyennées en division euclidienne comme le lissage d'avant. Un
  huitième est visé quand la surface, interpolée au centre de son quart de
  colonne (9, 3, 3, 1), passe STRICTEMENT son milieu ; la forme posée est la plus proche
  en huitièmes, à égalité la moins pleine. Hors de la sélection, la surface
  reste celle du MONDE — le bord s'y raccorde, recalculé à part dans un test.
- **Les escaliers prennent la forme que le jeu leur recalculerait**
  (`StairBlock.getStairsShape`) parmi ceux que l'opération pose, d'une colonne
  à l'autre, chunk voisin compris — croisé à une transcription indépendante
  sur un terrain de plots où les quatre marches tournantes apparaissent.
  L'escalier vertical reste droit : on ne connaît pas la règle du serveur
  pour lui.
- **On ne touche qu'entre l'ancien dessus et la nouvelle surface** : jamais
  une grotte comblée, la terre coupée par la surface prend une forme — jamais
  le bloc plein —, une dalle d'un lissage d'avant que la surface recouvre
  redevient pleine, et relisser ne fait pas monter le terrain (la moyenne
  bouge de moins d'un seizième de bloc).
- **Sur le terrain de démonstration** (une pyramide à gradins, un plateau, un
  cylindre : 105 × 55 × 105), **15 ms** pour 7 206 blocs écrits, dont
  1 520 quarts, 1 480 escaliers et 745 dalles (`editer --lisser-formes`, puis
  `--nomenclature`).
- **La fiche** (Opération › Lisser en formes) : le bloc plein, cinq
  interrupteurs, et la FAMILLE lue dans le pack par la règle du moteur — icône,
  nom et bloc de chaque genre, nombre de formes, ce qui manque ; une matière
  qui ne remplit pas sa case se refuse AVANT le clic, avec la phrase du
  moteur. Le lissage d'avant reste, sous le même `//smooth`.
- **Une teinte seulement où le jeu en met une** : le quart de bloc du serveur
  porte `tintindex` sur toutes ses faces, pierre comprise (171 modèles du
  codex) ; tout ce qui le portait se teignait en herbe, et chaque quart de
  pierre d'un lissage sortait VERT. L'herbe est réservée à l'herbe et ses
  cousines, le feuillage aux feuilles et lianes.

**85 mutations ciblées : 84 tuées, une équivalente** — le compte d'une
colonne quand l'opération ne compte pas, que la jonction ignore
(`op.compte()` décide avant elle). Neuf avaient d'abord survécu, chacune
faute d'un cas que personne n'avait écrit : une voisine sans sol à côté
d'une colonne qui n'est pas à zéro ; un état qui ne remplit rien sur assez
de colonnes pour bouger la moyenne ; une dalle en SURPLOMB d'une grotte ; un
habillage EMPILÉ recouvert ; une matière de dalles seules, où le bloc plein
sert vraiment, sur une terre que la surface entame ; des escaliers verticaux
que la règle du jeu tournerait ; un poteau au coin d'un huitième, dehors sur
deux axes.

### Les formes partout : sculpter, peindre, relief, pente, chemin, forme

```bash
cargo test -p tf-ops --test garde_forme --test lissage_formes --test terrassement --test relief
cargo test -p tf-app --test lissage_formes --test outils
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "4,-64,4,108,-10,108" --peindre minecraft:andesite --choix formes=oui --pack ../titisite/public/codex --compter
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-64,0,63,40,63" --pente "8,-41,32" "16,-33,32" --choix en_formes=oui --entier attenuation=0 --pack ../titisite/public/codex --compter
```

La consigne : « continue d'implémenter les blocs MF dans les autres modes —
le mode peinture et autre, ou le mode path ».

- **Sculpter** : « En formes » dans la fiche, et Ctrl + gauche devient un
  lissage EN FORMES sous le pinceau — l'opération « Lisser en formes »
  dans la forme du trait, la famille montrée dans la fiche. Rien d'autre au
  moteur : le trait est une forme, l'opération en prenait déjà une.
- **Peindre en gardant la forme** (`garde_forme.rs`) : l'interrupteur
  « Garder les formes » du pinceau, du mélange, du dégradé et du bruit. Le
  peintre choisit la matière par case comme avant ; chaque escalier, dalle,
  quart de bloc, mur, barrière… devient alors CELUI de la matière, tourné de
  même. Les propriétés passent par la règle de « Remplacer en gardant
  l'état », et la forme se MESURE : un arrivant qui ne remplit pas les mêmes
  huitièmes n'est pas la même forme. La dalle verticale du serveur devant
  l'andésite du jeu, qui n'a pas de `vertical`, reste en pierre et le journal
  le dit. Une section d'un seul bloc se repeint par sa palette, comme au
  pinceau ordinaire.
- **Le relief et la pente en formes** : la même carte visée, calculée en
  4 096ᵉ de bloc au lieu du bloc (`visee_en`, une seule règle : à `un = 1`
  c'est celle d'avant, et ses 52 tests passent inchangés), puis habillée
  par l'écrivain du lissage en formes. L'atténuation se fond sans marche ;
  une rampe de huit blocs sur quarante-huit colonnes reste à moins d'une
  demi-case de la rampe exacte, **en dalles seules** — un escalier n'épouse
  qu'une pente raide —, et à 45° elle est **en escaliers**, chacun de la
  forme que le jeu lui recalculerait. Ce qui monte est du bloc plein de la
  famille. Dans chaque colonne qui bouge, l'écriture reste entre l'ancienne
  et la nouvelle surface, une case de plus dessous pour une forme empilée
  que la surface recouvre (`cases_des_changements`) : une règle PAR COLONNE
  — au bord d'un ravin, les quarts d'une colonne lisent le fond, et une
  boîte commune laissait l'écrivain creuser la berge selon ce qu'il y avait
  ailleurs ; contre un mur, il l'aurait fait grimper. La forme ne dit que quelles colonnes bougent : un
  trait de pinceau qui élève de quatre pose au-dessus de ses propres cases.
- **Le seuil d'un huitième est strict** : au bord pile, un huitième est à
  moitié plein, et la case reste la moins pleine — sans ça, la rampe à 45°
  sortait en blocs coiffés d'un quart, zéro escalier.
- **Poser en formes** (`poser-formes`) : ce que l'outil Chemin et l'outil
  Forme envoient, « Habiller le dessus » allumé — la forme posée du bloc
  plein de la famille du bloc EN MAIN, puis son dessus moyenné le long de la
  forme SEULE, habillé dans la case du dessus et celle d'au-dessus. Un
  ruban qui monte d'un bloc toutes les quatre colonnes n'a plus une marche
  d'un bloc, et rien ne s'écrit hors du ruban. Une moyenne ne dépasse jamais
  la plus haute colonne : la case d'au-dessus d'une colonne qui monte est
  toujours dans la portée. (Depuis : les flancs et le dessous aussi, au
  huitième près — section suivante.)

**41 mutations ciblées sur ce qui est neuf** — la règle de la forme,
l'occupation lue, les étages du peintre, l'unité du relief, les cases des
changements, le dessus d'une forme : **39 tuées, deux équivalentes**. La
palette d'une bordure qui n'a rien peint n'est pas rendue à sa longueur :
une section rendue « rien » n'est jamais réencodée (`edition.rs`, le
`continue` sur `Etage::Rien`), l'entrée de trop meurt avec elle. Et la garde
« l'arrivant est le départ » : la règle des propriétés rend alors la même
clé, donc rien, pour tout état que le pack déclare. Cinq tours ont été
nécessaires : le premier a laissé six survivants, dont un plafond compté en
blocs que rien ne distinguait sous zéro, et trois sur la boîte d'écriture
qui ont mené à la règle par colonne — puis à retirer une marge du dessus
qui n'avait rien à défendre.

## 4. Le rendu

```bash
cargo run --release -p tf-render --example mesurer  -- <assets> [--region]
cargo run --release -p tf-render --example capture  -- <assets> vue.png 1600 --monde <monde> --zone "…"
```

### Sur une région PLEINE d'un vrai build (Mosslorn)

| | |
|---|---:|
| Quads gloutons | 3 241 796 → **51,87 Mo** |
| Poses de modèles | 1 775 664 → 10 169 366 faces → **29,86 Mo** |
| Les mêmes faces en quads | **162,7 Mo** — × 5,4 |
| **Total GPU** | **81,7 Mo** |
| Maillage | 219 ms |
| **Appels de dessin** | **2** |

### Sur la fixture, région pleine, décor par défaut

| | |
|---|---:|
| Quads | 4 141 777 → 66,27 Mo |
| Poses | 2 385 953 → 48 520 638 faces → **39,04 Mo** |
| en quads | **776,33 Mo** — **× 19,9** |

La fixture surestime la géométrie d'un facteur deux (voir § 5) ; ce qui reste
vrai des deux côtés, c'est qu'émettre ces faces en quads coûte un ordre de
grandeur de plus que les poser.

### Deux décisions de conception, et leur mesure

**Une POSE par bloc, pas des quads.** La géométrie d'un état vit UNE fois :
deux dalles de chêne côte à côte n'ont pas deux modèles, elles ont deux
positions. La table de géométrie pèse 868 ko pour 670 états de modèle, quel que
soit le nombre de blocs qui les portent.

**Un seul appel de dessin par passe.** Chaque pose a un nombre de faces
différent — six pour une dalle, jusqu'à 492 pour le pire bloc du serveur — donc
« n faces par instance » n'existe pas. La pose porte le RANG de sa première
face dans le flot global, et le sommet retrouve la sienne par dichotomie :
vingt itérations sur un million de poses, zéro octet par face.

**Et l'instance gloutonne fait 16 octets**, pas 32 : un quad tombe toujours sur
un bord de bloc et tient dans sa section — cinq bits par axe, quatre par
dimension, trois pour la face. Sur une région, 132,54 Mo deviennent 66,27. La
vérification n'est pas un compte d'octets : la capture d'un vrai build est
**identique octet pour octet** avant et après.

### Fidélité

La couleur de l'herbe rendue est **(82, 109, 48)** contre **(84, 109, 51)** dans
le jeu. L'écart est celui entre multiplier en sRGB (ce que fait Minecraft) et
multiplier en linéaire (ce que fait un pipeline correct).

### Un quart de chaque face manquait, et les textures étaient de travers

```bash
cargo test -p tf-render --test orientation
cargo test -p tf-assets --test uv
TF_PACK=../titisite/public/codex cargo test -p tf-assets --test codex_reel -- --nocapture
```

Deux défauts du rendu depuis sa première image, trouvés ensemble par un test
qui posait une tuile à QUATRE quadrants pour vérifier le sens des textures :

1. **Un quart de chaque face n'était jamais dessiné.** Les deux shaders
   lisaient le numéro de sommet comme un coin (`i & 1`, `(i >> 1) & 1`) sous
   un commentaire qui parlait d'indices « 0, 1, 2, 2, 1, 3 » — qu'aucun
   tampon ne fournissait. Le second triangle recouvrait le premier, et le
   triangle entre les coins (0, 1), (1, 1) et le centre de chaque face
   restait vide. Derrière, on voyait l'intérieur du bloc ou la face d'en
   face : sur le socle de béton de Mosslorn, un motif régulier de dents de
   scie sombres, pris pour un décor Minefield. Les faces sont pleines
   maintenant, pour le même nombre de fragments — l'ancien découpage
   dessinait deux fois un quart pour en oublier un autre.
2. **Le sens des textures était faux sur cinq faces sur six.** Le rendu
   posait `u` le long du premier axe du plan et `v` le long du second,
   partout : le nord sortait tourné d'un demi-tour, le sud et le dessous
   retournés, l'est et l'ouest couchés — **73 points faux sur 96** sur un
   cube NON tourné. Invisible sur la pierre et les planches ; la frange
   d'herbe d'un côté de `grass_block` passait en bas du bloc.

La règle du jeu est transcrite dans `tf-assets/src/uv.rs` : l'ordre des
sommets de chaque face (`FaceInfo`), le coin d'uv de chacun décalé par la
rotation de la face (`BlockFaceUV`), la variante qui tourne les sommets — la
texture SUIT la géométrie, une bûche couchée garde ses fibres le long de son
axe — et `uvlock`, qui recalcule les uv pour qu'elle reste alignée sur le
monde (`FaceBakery::recomputeUVs`, `BlockMath::getUVLockTransform`). Mesuré
sur le codex : `uvlock` porte **23 401 des 32 588 variantes tournées** (72 %),
sur 622 blocs dont 474 `minefield:*` — tous les escaliers, barrières, murets
et boutons. Le rendu reçoit trois choses par face : les uv de deux coins et
l'échange des axes — un bit de plus dans le mot `face` d'une face de modèle,
trois bits libres de `geo` pour une face gloutonne, qui répète la tuile
entière (aucun cube plein du pack n'en déclare une portion).

Vérifié trois fois, et aucune ne relit la transcription : les uv par défaut
sont la PROJECTION de l'élément sur sa face ; sans `uvlock`, le sens rendu
redonne en chaque sommet tourné ce que le jeu y attache avant rotation (400
éléments tirés au hasard, toutes rotations) ; avec, une face aux uv par
défaut montre la projection de l'élément TOURNÉ. Au pixel, par les deux
passes, dix variantes : 1 920 points. **23 mutations, 23 tuées.**

### Les lignes du calque se découpent AVANT le GPU

```bash
cargo test -p tf-render --test champ --test rendu
```

La caméra est presque toujours DANS la boîte d'une `.mca` — 512 blocs de côté,
toute la hauteur du monde — et certaines de ses arêtes passent donc derrière
elle. Le GPU les découpe au plan proche, exactement ; mais à 0,1 bloc de l'œil,
l'extrémité découpée tombe des centaines de largeurs d'écran plus loin, et
llvmpipe s'y perd. Mesuré sur la même arête, en ne tournant que le regard :

| | pixels dessinés | sans la découpe |
|---|---:|---:|
| regard vers l'arête | 288 | **14 842** — un escalier de marches de 64 pixels |
| regard un peu plus loin | 399 | **0** — la ligne disparaît |

Le premier défaut se voyait (un aplat rouge au bord de la capture des
composants) ; le second non, et la même capture avait perdu ses arêtes de
`.mca` sans que personne le remarque. Les lignes se découpent maintenant aux
six plans du tronc de vue, au processeur, en coordonnées homogènes, à chaque
dessin (`Lignes::dans_le_champ`) : plus rien de ce qui part au GPU ne sort de
l'écran, et la capture a retrouvé ses arêtes. **19 mutations, 19 tuées** —
chacun des six plans, les deux bornes du paramètre, le rejet trivial, les
extrémités, la transposée de la matrice, l'appel, le compte des sommets et
celui des appels de dessin.

Le coût est par image, au processeur : **≈ 33 ns par segment** (meilleur de 200,
segments tirés au hasard — sur mille segments rejoués, le prédicteur de
branchements apprend la séquence et le chiffre tombe à 11 ns, qui ne vaut
rien). Les 228 segments d'une capture ordinaire : quelques microsecondes.
Voir § 7 pour ce que ça devient avec des centaines d'instances de
composants.

### L'eau et la lave : une passe à elles

```bash
cargo test -p tf-mesh --test fluides --test chantier
cargo test -p tf-render --test fluides
cargo bench -p tf-mesh -- fluides        # la passe, profil par profil
cargo bench -p tf-mesh -- ocean          # seize chunks d'océan, de bout en bout
```

Le pack ne dit rien des fluides : `block/water` est un modèle sans élément, et
le jeu dessine l'eau avec son propre code (`LiquidBlockRenderer`). Ce qu'on en
sait vient de l'ÉTAT — `level`, `waterlogged=true`, et cinq blocs pleins d'eau
en dur (varech, herbes marines, colonne de bulles). L'eau reste de l'AIR pour
les deux passes de blocs ; une troisième la dessine, sur les règles du jeu
transcrites à la lettre : la hauteur d'un coin est la moyenne pondérée des
quatre colonnes qui le touchent, un côté monte jusqu'aux deux coins de son
bord, le sens du courant tourne la texture du dessus, et une face ne se
dessine ni contre le même fluide ni contre un bloc opaque.

**Vérifiée contre une référence INDÉPENDANTE** : `tests/fluides.rs` transcrit
le code du jeu case par case, sans rien partager avec la passe, et les deux
se croisent sur soixante mondes tirés d'une graine — **252 616 faces**. C'est
ce croisement qui a trouvé le seul défaut de la première écriture : les faces
±X au bord d'une section, parce que la rangée était MASQUÉE avant d'être
décalée. Mutations : 21 sur 21 tuées dans la passe, 10 sur 10 au rendu, 13 sur
13 dans le remaillage et la coque, 7 sur 7 pour la noyade.

**Au GPU, une face fait vingt octets** : la géométrie empaquetée des quads,
quatre hauteurs de coin sur un mot, la couche d'atlas et l'angle du courant.
Une seule arène, deux pipelines : la LAVE, opaque, avec la profondeur ;
l'EAU, après tout ce qui est opaque, mélangée à ce qu'elle recouvre et sans
écrire la profondeur. Deux appels de dessin de plus, seulement quand la scène
porte un fluide. L'arène partage les emplacements de celle des quads — une
face d'eau et le mur qu'elle touche se placent par la même table.

| par section de 16³ (`cargo bench -p tf-mesh -- fluides`) | passe | faces |
|---|---:|---:|
| sans fluide — jamais appelée : la palette le dit | 8,3 µs | 0 |
| fond de mer | 14,8 µs | 0 |
| lac (une surface) | 33,5 µs | 1 |
| rivière en pente (rien ne fusionne) | 41,5 µs | 256 |
| salle inondée, décor inondé | 30,4 µs | 1 |

Sur une vraie save (Mosslorn, 8 × 8 chunks d'un build Minefield, `capture`) :
**5 493 faces de fluide, 0,11 Mo**, pour 425 332 quads.

**Une section NOYÉE ne coûte rien** : rien qu'un fluide, sans modèle, et le
même fluide sur ses six faces. Elle rend le lot vide que les trois passes
auraient rendu, sans les faire — sur les palettes, en O(1). Seize chunks
d'océan (`-- ocean`) : **80,6 → 74,5 ms** sur un fil. Modeste ici, parce que
seule la couche du milieu de chaque colonne est noyée — la surface porte de
l'air, le fond touche la pierre. Elle rend un lot VIDE et pas `None` : la
noyade dépend des palettes des VOISINES, qu'une édition loin de leur
frontière change sans les faire remailler, et un rechargement complet la
verrait autrement.

**Le remaillage lit maintenant en diagonale.** Un coin de surface est la
moyenne de quatre colonnes : creuser la case au coin d'une section change la
surface de sa voisine en DIAGONALE, que la croix ne remaille pas.
`voisines_fluides` ajoute les sections qui portent une case de fluide À UN
BLOC de l'édition — à la CASE, pas à la palette : sur `Terrain`, dont chaque
section porte une poche d'eau, la règle par palette remaillait les vingt-six
voisines de toute édition, **60 sections au lieu de 11** pour les deux bouts
d'un déplacement. Le rechargement de zone qu'on traque, revenu par la porte
des fluides.

**Ce que ça change au vol** (`--example vol -- --gpu synchro`, médiane de
trois) : sur `Build`, rien — 2,38 ms, 6 à 8 images sur 400 au-delà de 8 ms ;
le bâti ne porte pas d'eau et la passe ne tourne pas. Sur `Terrain`, 1,18 ms
et **59,8 Mo résidents au lieu de 23** : le codex des tests déclare
maintenant l'eau et la lave comme le jeu les livre — sans élément —, et
`Terrain` en sème 0,6 % de cases ISOLÉES dans la roche, qui découvrent
chacune les six faces de pierre autour d'elles. Un artefact de la fixture —
un vrai sous-sol groupe son eau en nappes —, qui rend `Terrain` plus
pessimiste pour le rendu. Il ne mesure pas le rendu : c'est `Build` qui le
mesure.

---

## 5. Les règles de transformation de blocs

```bash
cargo run --release -p tf-blocks --example deriver -- <pack>
```

910 blocs Minefield portent un état, avec quatre propriétés que le vanilla n'a
pas. Une table écrite à la main est impraticable : les règles sont **dérivées**
des `blockstates`.

| | rot 90° | rot 180° | rot 270° | miroir E-O | miroir N-S |
|---|---:|---:|---:|---:|---:|
| **minefield** (910 blocs) | 99,3 % | 99,3 % | 99,3 % | **97,0 %** | 97,0 % |
| **minecraft** (345 blocs) | 99,4 % | 99,7 % | 99,4 % | 99,7 % | 100,0 % |

Et surtout, **deux contrôles qui ne relisent pas le raisonnement** :

| | |
|---|---:|
| Lois du groupe, sur 33 844 états | **0 faute** |
| Formes comparées au SOLIDE transformé, sur 132 380 couples | 1 351 fausses |
| … dont **déjà annoncées** par la dérivation elle-même | **1 351 — toutes** |

Les lois du groupe ne savent pas voir une règle fausse : une règle qui
tournerait tout d'un quart de trop les passerait toutes. C'est le second
contrôle qui décide, et il a trouvé 3 431 couples faux pendant que le premier
était au vert. Ce qui reste est NOMMÉ (`Manque::FormeApprochee` et cie), pas
tu.

---

## 6. Ce que valent les fixtures

```bash
cargo run --release -p tf-bench --example profil_build
```

Aucune fixture binaire dans le dépôt : tout se construit depuis une graine.
Deux profils, et les confondre fausse tout — `Terrain` mesure Anvil, `Build`
mesure le rendu.

**Une correction mesurée**, sur deux mondes réels sans rien de commun :

| | fixture `Build` | Minefield | Mosslorn |
|---|---:|---:|---:|
| Blocs posés | 31,4 % | 1,3 % | **30,2 %** |
| Blocs-modèles, part des posés | 9,1 % | 7,6 % | **5,8 %** |
| Cuboïdes par bloc-modèle | 3,58 | 1,54 | **1,75** |

La densité était juste. Le nombre de cuboïdes est **deux fois trop
pessimiste** : les blocs-modèles qu'on pose vraiment sont des plantes en croix
à deux cuboïdes (`grass` 615 976 × 2, `moss_carpet` 559 948 × 1), pas des
meubles à trente.

**La fixture n'est pas recalibrée pour autant.** Lui inventer une distribution
de placement qu'on n'a mesurée que sur du vanilla la rendrait fausse sans qu'on
sache dans quel sens. Le dimensionnement ABSOLU vient des vrais mondes ; le
bench reste un instrument de COMPARAISON, où un pessimisme uniforme ne trompe
sur rien. Détail : `fixtures.md`.

---

## 6 bis. Ce qu'une région coûte à rendre résidente

```bash
cargo run --release -p tf-app --example residence
cargo run --release -p tf-app --example residence -- 16   # côté en chunks
```

La phase 5 promet « 800 régions, vol continu, RAM bornée, aucune pause > 8 ms ».
Ce chiffre se budgète, il ne s'espère pas — et ce dépôt a payé trois fois le
piège n° 1. Mesuré sur une région pleine (1 024 chunks, 24 576 sections),
médiane de 3, écart entre passes **< 2 %** :

| | disque | lire | décoder | mailler | **TOTAL** |
|---|---:|---:|---:|---:|---:|
| `Terrain` (sous-sol) | 8,4 Mo | 2,6 ms | 45,9 ms | 42,6 ms | **91,1 ms** |
| `Build` (bâtiment) | 24,1 Mo | 7,1 ms | 117,5 ms | 236,9 ms | **361,5 ms** |

Avant l'audit (§ 3, « L'audit »), sur la même machine : 245 et 908 ms — le
décodage se faisait sur un seul fil (118 et 495 ms), et le maillage payait
un voisinage lu case par case (125 et 404 ms). La première version de ce
tableau, mesurée un autre jour, disait 220 et 867.

Maillage parallèle contre séquentiel : **× 3,6** et **× 3,5** (4 cœurs). Les
deux chemins rendent le même nombre de quads — l'exemple l'affirme en
assertion, pas en commentaire.

**Ce qui reste résident**, puisque la fenêtre est plafonnée en OCTETS :

| | grille | maillage | **TOTAL** | par chunk | 2 Go tiennent |
|---|---:|---:|---:|---:|---:|
| `Terrain` | 27,2 Mo | 0,6 Mo | **27,9 Mo** | 27 ko | 72 régions |
| `Build` | 85,3 Mo | 100,7 Mo | **186,0 Mo** | 182 ko | **11 régions** |

Quatre conclusions, et elles décident la phase 5 :

1. **La contrainte qui mord est la MÉMOIRE, pas le temps.** Deux gigaoctets ne
   tiennent que **onze régions bâties** sur les 800 annoncées. L'éviction
   n'est donc pas une optimisation à ajouter plus tard, c'est le sujet.
2. **Les deux fixtures diffèrent d'un facteur 6,7 en résidence**, et elles
   n'ont pas le même poste dominant : sur du sous-sol la grille pèse 45 fois le
   maillage, sur du bâti le maillage passe DEVANT la grille (100,7 contre
   85,3). Dimensionner une fenêtre de résidence sur `Terrain` la ferait
   déborder d'un ordre de grandeur sur un vrai build. `docs/fixtures.md` le
   disait déjà pour le rendu ; ça vaut aussi pour la mémoire.
3. **Aucune région ne se charge en une image.** 361 ms font **45 images à
   8 ms** (108 avant l'audit), soit 0,75 s à 60 im/s. Un vol qui traverse une région plus vite que
   ça distance le chargeur : il doit donc vivre dans un FIL, et le fil
   principal ne faire que poser ce qui est prêt.
4. **On lit à la RÉGION, on décode au chunk.** Un chunk demandé seul coûte
   4,74 ms contre 0,47 ms amorti — **× 10**, parce que le `.mca` est relu à
   chaque appel. Streamer au chunk gaspillerait **4,4 s par région** en
   relectures. C'est la mesure qui choisit l'unité de lecture, et elle dit
   l'inverse de l'unité d'affichage.

**Ce que ce relevé ne dit pas** : la part de `Build` dépend de
`densite_decor`, qui est un RÉGLAGE et non une mesure (55 % le long des murs).
Et les blocs-modèles de la fixture portent 3,58 cuboïdes là où deux mondes
réels en donnent 1,54 et 1,75 : la résidence d'un vrai build sera donc plus
basse que 186 Mo, sans qu'on sache de combien. Le chiffre qui engage est
l'ORDRE de grandeur et le rapport entre les deux postes, pas la décimale.

### Et ce que la fenêtre en fait

Le rapport maillage / grille vaut **0,022** sur du terrain et **1,18** sur du
bâti — un facteur **54** entre les deux fixtures. C'est ce chiffre, et lui
seul, qui a décidé la forme de la pesée : un poids estimé à la pose, avant le
maillage, aurait voulu dire choisir une des deux fixtures et se tromper d'un
ordre de grandeur sur l'autre, c'est-à-dire sur Minefield, qui est du bâti.

La cellule est donc pesée APRÈS son maillage, et l'éviction que la pesée
déclenche part à l'appel suivant, dans le même remaillage que les arrivées :
la payer tout de suite demanderait une seconde recopie d'arène en O(scène) —
27 ms mesurés — à chaque image d'un vol. Un `integrer` sur lot vide suffit à
converger, donc une caméra immobile n'en reste pas moins bornée.

Trois postes, pas deux : les sections de la grille, le `Vec<Quad>` du chantier
**et** sa copie packée dans l'arène. Un `Quad` fait 32 octets en mémoire
contre 16 une fois packé ; ne compter que la forme GPU sous-compterait le
maillage d'un tiers, sur la moitié la plus lourde d'une région bâtie.

Mesuré sur du bâti streamé (8 × 8 chunks, 197 cellules), sous un tiers du
budget qu'il faudrait :

| | résident | évictions | rechargements de zone |
|---|---:|---:|---:|
| sans plafond | 20,2 Mo | 0 | 0 |
| plafond à 6,7 Mo | **6,6 Mo** | 39 | **0** |

Le second chiffre est celui qui compte : borner la mémoire ne ressuscite PAS
le rechargement de zone, qui est le défaut ayant coûté le plus cher aux deux
applications précédentes.

### Ce qu'une image de VOL coûte — et la promesse n'est pas tenue

```bash
cargo run --release -p tf-app --example vol                 # codex écrit à la volée
cargo run --release -p tf-app --example vol -- --pack <assets>
TF_PHASES=1 cargo run --release -p tf-app --example vol     # le détail par phase
```

Une caméra vole sur deux régions écrites sur disque, par le MÊME chemin que la
coque (`tf_app::pilote`), cadencée à 60 images par seconde — rayon 6, deux
cellules intégrées par image, 400 images :

| | médiane | p95 | pire | images > 8 ms | cellules posées |
|---|---:|---:|---:|---:|---:|
| `Terrain` | 3,9 ms | 5,7 ms | 13,6 ms | 4 / 400 | 796 |
| `Build` | **35,1 ms** | **76,6 ms** | **103,6 ms** | **396 / 400** | 794 |

**Sur du bâti, la promesse « aucune pause > 8 ms » n'est pas tenue**, et de
loin : quatre images sur quatre la ratent. Or Minefield est du bâti. Le détail
par phase (`TF_PHASES`) dit où part le temps, sur `Build` :

| | médiane | pire |
|---|---:|---:|
| recopie des deux arènes | **26,2 ms** | 81,4 ms |
| maillage (deux cellules et leur marge) | 12,3 ms | 41,8 ms |

Deux conclusions, et elles décident la suite :

1. **C'est la recopie d'arène, et elle GRANDIT avec la scène.** Le vol ne
   remplit que 178 Mo — le budget par défaut est de 1,5 Go, donc rien n'est
   évincé. Une scène qui remplit son budget pèse huit fois plus, et la même
   image coûterait plusieurs centaines de millisecondes. Les tampons par
   SECTION ne sont donc pas une finition : c'est ce qui bloque la phase.
2. **Le maillage, lui, est borné par image** — il ne dépend que des deux
   cellules intégrées et de leur marge — mais il se fait en SÉQUENCE, là où
   le chargement complet maille en parallèle (× 2,4 sur du bâti).

Le premier essai de cette mesure rendait **0,01 ms par image pour zéro
cellule posée** : les quatre cents images s'enchaînaient en 4 ms, avant que le
fil ait lu une seule région. Elle est maintenant cadencée comme une fenêtre,
et elle REFUSE de rendre un chiffre si moins de cent cellules sont arrivées.

#### Après les places stables (arènes à emplacements)

Chaque section a maintenant sa PLACE dans les deux arènes, et un remplacement
n'écrit que les siennes ; ce qu'il libère devient un trou que les shaders
rendent dégénéré. Même vol, même machine :

| `Build`, médiane (pire) | avant | après |
|---|---:|---:|
| arène des quads | 18,8 ms (39) | **1,2 ms** (17) |
| arène des modèles | 16,0 ms (45) | **0,8 ms** (18) |
| image entière | 35,1 ms | **15,6 ms** |
| images > 8 ms | 396 / 400 | 285 / 400 |

**Ce qui domine ensuite est le MAILLAGE**, 12,5 ms en médiane et 56 au
pire. Deux leviers, mesurés séparément :

| `Build` | maillage, médiane | image, médiane | p95 | images > 8 ms |
|---|---:|---:|---:|---:|
| places stables | 12,5 ms | 15,6 ms | 25,2 ms | 285 / 400 |
| + maillage partiel en PARALLÈLE | 4,7 ms | 8,3 ms | 13,5 ms | 214 / 400 |
| + marge en CROIX au lieu d'une boîte | **3,5 ms** | **6,3 ms** | **9,6 ms** | **68 / 400** |

La croix : le mailleur ne lit que les six voisins par face, donc une colonne
qui arrive ne change le maillage que de ses quatre voisines par face — cinq
colonnes remaillées au lieu des neuf de la boîte élargie. `Terrain` passe
entièrement sous le budget : 1,5 ms en médiane, 5,0 au pire, zéro image au-delà.

**Les pics des arènes étaient des agrandissements de `Vec`**, et rien
d'autre : mesuré, chaque pic de plus de quatre millisecondes coïncidait avec
un doublement de capacité — 16 ms pour passer de 1,2 à 2,4 millions
d'instances, 6,6 ms pour les poses — et aucun tassement n'a eu lieu. Un
doublement recopie tout ce que le tableau porte : une scène qui remplit son
budget aurait figé l'image plus d'un dixième de seconde. Les deux arènes sont
maintenant rangées par PAGES de 65 536 éléments (`tf_render::Pages`) ; grandir
ajoute une page et ne déplace rien, et le GPU se remplit page par page.
Médiane de trois vols :

| `Build` | arène des quads, pire | modèles, pire | image, médiane | p95 | images > 8 ms |
|---|---:|---:|---:|---:|---:|
| `Vec` | 16,3 ms | 7,2 ms | 6,3 ms | 9,6 ms | 68 / 400 |
| pages | **2,1 à 4,4 ms** | **1,8 à 3,0 ms** | **5,9 ms** | 8,9 ms | **42 / 400** (28 à 47) |

Ce qui reste dans la queue est le MAILLAGE : 8 à 20 ms au pire, selon la
passe.

#### Ce que la FENÊTRE payait en plus : la scène GPU refaite à chaque arrivée

Les chiffres ci-dessus s'arrêtaient aux arènes. La coque, elle, appelait
ensuite `regarnir`, qui reconstruisait la scène GPU ENTIÈRE à chaque image où
une cellule arrivait : tampons remplis de tout le monde, deux pipelines
recompilés, atlas remonté avec ses mips. Un rastériseur logiciel ne le montre
pas à l'écran, donc personne ne l'avait mesuré. `--gpu` ajoute cette étape à
la mesure — `refaire` est l'ancienne, `synchro` la nouvelle
(`Scene::synchroniser`, qui n'envoie que ce que les arènes ont réécrit).
Médiane de trois vols ; « étape GPU » est le temps du fil principal pour
cette seule étape, sur les images où elle a lieu :

```bash
cargo run --release -p tf-app --example vol                  # les trois modes
cargo run --release -p tf-app --example vol -- --gpu synchro
```

| | GPU | image, médiane | pire | images > 8 ms | étape GPU, médiane / pire | envoyé sur le vol |
|---|---|---:|---:|---:|---:|---:|
| `Terrain` | aucun | 1,53 ms | 4,9 ms | 0 / 400 | — | — |
| `Terrain` | refaire | 8,79 ms | 21,1 ms | 322 / 400 | 7,11 / 16,9 ms | 96 Mo |
| `Terrain` | **synchro** | **1,80 ms** | 4,7 ms | **0 / 400** | **0,09 / 0,5 ms** | **1 Mo** |
| `Build` | aucun | 5,97 ms | 16,0 ms | 39 / 400 | — | — |
| `Build` | refaire | 25,65 ms | 57,8 ms | 397 / 400 | 18,22 / 56,1 ms | 14 965 Mo |
| `Build` | **synchro** | **6,29 ms** | 25,3 ms | **58 / 400** | **0,39 / 2,5 ms** | **196 Mo** |

Deux lectures. **Ce que la fenêtre montrait vraiment était trois à quatre fois
pire que ce que la mesure des arènes annonçait** : 25,7 ms et 397 images sur
400 au-delà du budget, là où l'on croyait 6 ms. Et une fois synchronisée,
l'étape GPU ne pèse plus que 0,4 ms : ce qui reste dans la queue est bien le
maillage, comme la ligne `aucun` le dit.

Les tampons grandissent au GPU par moitiés, l'ancien contenu passant dans le
neuf par une copie GPU → GPU ; cette copie est soumise SEULE, avant toute
écriture, parce qu'une écriture passe au début de la soumission suivante et
serait écrasée par elle. Les poses sont liées à leur nombre EXACT — la
dichotomie du shader va jusqu'à `arrayLength` — et reliées dès que ce nombre
change. Trois tests au pixel et à l'octet, onze mutations, zéro survivant ;
deux d'entre elles passaient tant que les tampons grandissaient pile à la
taille demandée.

#### Sur un VRAI GPU — le premier essai, sous Windows

Le `vol.exe` compilé depuis ce dépôt, lancé par l'utilisateur sur sa machine
(le 29 septembre, une seule exécution, sans `--gpu` donc les trois modes) :

| | GPU | image, médiane | p95 | pire | images > 8 ms | étape GPU, médiane / pire | envoyé sur le vol |
|---|---|---:|---:|---:|---:|---:|---:|
| `Terrain` | aucun | 1,02 ms | 1,47 ms | 2,2 ms | 0 / 400 | — | — |
| `Terrain` | refaire | 5,27 ms | 7,78 ms | 10,7 ms | 13 / 400 | 4,24 / 8,6 ms | 4 726 Mo |
| `Terrain` | **synchro** | **1,43 ms** | **2,30 ms** | **3,8 ms** | **0 / 400** | **0,25 / 1,6 ms** | **57 Mo** |

Trois lectures. **La synchronisation tient sur une vraie carte** : aucune
image au-delà du budget, 0,25 ms d'étape GPU en médiane — et l'ancienne
reconstruction y aurait envoyé 4,7 Go pour ce vol, quatre-vingt-trois fois
plus. **Les comptes se transposent** : 798 cellules posées et 59,8 Mo
résidents, comme ici. **Ce n'est que `Terrain`** — la fixture qui mesure
Anvil ; les lignes `Build`, qui mesurent le rendu et portent la promesse pour
Minefield, ne sont pas dans ce qui a été rapporté. Une mesure, une machine :
c'est un premier point, pas une conclusion.

#### Trois défauts de justesse, trouvés en découpant la queue

La découpe par image (`TF_PHASES`, une ligne `IMAGE` par image dans `--example
vol`) a d'abord attribué la queue : sur les images au-delà de 8 ms, le
MAILLAGE domine, sauf pour cinq pics de 8 à 31 ms qui tombent tous dans la
soumission — et coïncident exactement avec un agrandissement des tampons
d'instances ou de poses, dont llvmpipe exécute la copie sur le processeur
(13,9 ms pour 35 Mo). Sur un vrai GPU cette copie est asynchrone : à
remesurer là, pas à optimiser ici.

Chercher à réduire le maillage a fait trouver autre chose :

1. **L'identifiant 0 n'était pas l'air.** Le mailleur remplissait ce qui
   manque avec `0` ; or 0 est le premier état DÉCODÉ — `minecraft:deepslate`
   ici. Un chunk non chargé était un mur de deepslate invisible : faces de
   bord effacées, et `Monde::solide` répondait vrai dans le vide, donc le
   réticule s'y arrêtait. Ce qui manque vaut maintenant `tf_mesh::ABSENT`.
   La scène montre désormais sa coupe au bord de ce qui est chargé, et ça se
   paie : `Terrain` passe de 18,5 à 23,4 Mo résidents et de 1,6 à 2,2 ms
   par image en médiane — le prix d'une image juste, pas une régression.
2. **Éditer une cellule streamée la trouait.** `remailler` relisait en
   serrant sur la zone d'ouverture, règle d'avant le streaming : la section
   éditée disparaissait de la scène, pour toujours. Il relit maintenant les
   visées dont la cellule est résidente, et repèse ce qu'il a touché.
3. **Une voisine n'est remaillée que si le contenu la touche.** Son maillage
   ne dépend d'une section que par l'opacité de la couche qui la borde :
   `Build` remaille 23 % de sections en moins (95 016 → 73 276 sur le vol),
   9 % de maillage. Modeste sur ce bâti, qui touche ses bords partout ; un
   build entouré d'air n'en remaille plus aucune.

| médiane de trois, `--gpu synchro` | image, médiane | images > 8 ms |
|---|---:|---:|
| `Terrain` | 2,2 ms | 0 à 3 / 400 |
| `Build` | 6,4 ms | 50 à 74 / 400 |

La queue de `Build` reste celle du maillage sur le fil principal, et elle ne
descendra pas sous 8 ms tant qu'il y restera : c'est la prochaine pièce.

#### Le maillage quitte le fil principal

Une fois les arènes, le GPU et les parcours réglés, la queue de `Build` était
le MAILLAGE : 3,5 ms par image en médiane, jusqu'à 7, sur le fil qui
dessine. Il part maintenant sur une réserve de fils avec un EXTRAIT de la
grille (`Grille::extrait` : les sections visées, leurs vingt-six voisines,
leurs biomes — des `Arc`, pas des copies), et revient plus tard. Les cellules
sont inscrites à la résidence dès leur arrivée — la demande ne redemande pas
ce qui se maille — et repesées au retour de leur maillage.

**Les résultats s'appliquent dans l'ordre de DÉPART**, jamais dans celui de
retour : chaque extrait est la grille à son départ, et un vieux maillage
appliqué après un neuf remettrait à l'écran ce qui n'est plus. Une édition
vide d'abord l'atelier puis se maille sur place ; un rechargement oublie ce
qui était en route. Les trois se vérifient en forçant un retour tardif
(`tests/atelier.rs`) et en comparant la scène à un maillage complet de sa
grille (`maillage_juste`) ; trois mutations, zéro survivant — la troisième
passait tant que l'édition du test posait un bloc ENFOUI, qui ne change
aucune face visible.

Puis la contention : la réserve globale prend tous les cœurs, et le fil
principal se retrouvait à six fils pour quatre cœurs avec le fil de
chargement. La réserve du maillage garde un cœur libre.

| `Build`, médiane de trois | image, médiane | p95 | images > 8 ms |
|---|---:|---:|---:|
| maillage sur le fil principal | 6,4 ms | ~9,5 ms | 50 à 74 / 400 |
| hors du fil, réserve globale (4 fils) | 3,3 ms | 7,0 à 10,3 ms | 9 à 40 / 400 |
| hors du fil, un cœur laissé libre (3 fils) | **2,6 ms** | **5,8 à 6,5 ms** | **6 à 10 / 400** |

`Terrain` : 0,85 ms en médiane, 0 à 2 images au-delà de 8 ms. Les images qui
restent au-delà sont les AGRANDISSEMENTS de tampon GPU — 33 à 39 ms quand
llvmpipe exécute sur le processeur la copie de 35 Mo d'un ancien tampon vers
le neuf. Sur un vrai GPU cette copie est asynchrone : c'est là, et pas ici,
que la promesse « aucune pause > 8 ms » se vérifiera.

#### Trois parcours de la scène par image, qui grandissaient avec elle

Le vol par défaut ne remplit que 178 Mo ; le budget déclaré est de 1,5 Go.
Au rayon 16 (`--rayon 16`, 265 Mo au bout du vol), la découpe montrait deux
phases qui MONTAIENT à mesure que la scène grandissait — le signe d'un
parcours en O(scène) :

| médiane par tranche de 100 images | 0–100 | 100–200 | 200–300 | 300–400 |
|---|---:|---:|---:|---:|
| `chantier` (liste filtrée et retriée) | 0,10 | 0,30 | 0,40 | 0,50 ms |
| `peser` (tous les lots visités) | 0,10 | 0,20 | 0,30 | 0,40 ms |
| les deux, avec `Maillages` | 0,20 | 0,20 | 0,20 | 0,20 ms |

À 1,5 Go ils auraient pesé plusieurs millisecondes par image à eux deux. Le
maillage de la scène est maintenant tenu PAR SECTION (`tf_mesh::Maillages`) :
un remplacement coûte ce qu'il remplace, la pesée cherche les lots qu'elle
veut au lieu de les parcourir tous, et les totaux se tiennent au lieu de se
resommer. Reste un parcours en O(résidentes) : la liste des cellules
résidentes, recopiée pour la demande à chaque image où le fil est libre —
0,1 ms à 767 cellules.

#### Une arrivée rechargeait la zone — en boucle

Ouverte sur le vrai codex, la fenêtre a rechargé la zone **cinquante-trois
fois en trente secondes**. Les crânes d'oiseau du serveur sont en 32 × 32 ;
une cellule qui en amenait un dépassait le côté de l'atlas, et le repli était
de RECHARGER. La zone rechargée ne contenait pas la cellule, l'atlas renaissait
au même côté, la caméra redemandait la cellule — et tout recommençait, chaque
fois en O(zone). L'atlas grandit maintenant sur place (`Atlas::etendre`) : les
couches déjà montées sont agrandies au plus proche voisin sans changer
d'indice, et le résultat est pixel pour pixel celui d'un bâti direct. Même
fenêtre, même codex : **zéro rechargement**, un agrandissement 16 → 32 px, et
une synchronisation GPU de 0,4 ms en médiane.

---

## 7. Ce qui n'est pas fait, et ce qui n'est pas mesuré

Chiffré quand c'est possible — un trou nommé vaut mieux qu'un trou tu.

| Manque | Ce que ça coûte aujourd'hui |
|---|---|
| **Les éléments PENCHÉS sont dessinés droits** | 299 blocs du pack déclarent un élément tourné d'un angle qui n'est pas droit — les croix de plantes à 45°, des décors inclinés : la passe de modèles ne connaît que des boîtes alignées sur les axes |
| **Une face tournée sous `uvlock` compte son angle à l'envers** | c'est la formule du jeu, transcrite telle quelle : sans rotation de variante, une face tournée de 90° y passe à 270°. Juste pour toute face non tournée — tous les escaliers et barrières du pack — et c'est ce signe même qui les garde alignés sur le monde |
| **L'eau translucide n'est pas triée** | ses faces se mélangent dans l'ordre de l'arène, pas du plus loin au plus proche : deux surfaces d'eau l'une derrière l'autre peuvent se composer dans le mauvais ordre. Invisible à travers UNE épaisseur d'eau, le cas courant ; un tri par section, à chaque image, est la marche suivante |
| **Les textures animées sont figées sur leur première image** | l'eau et la lave du jeu ondulent ; ici elles sont immobiles. Vrai de tous les blocs animés, pas seulement des fluides |
| **Le voile d'eau (`water_overlay`) manque au codex** | aucun modèle ne le cite, donc le site ne l'a pas extrait : contre le verre et les feuilles, l'eau prend la texture de courant. Présent dans tout `.jar`, donc juste avec une installation |
| **La couleur d'eau d'un codex est celle du réglage** | un codex n'a pas `data/` : l'eau prend #3F76E4, la couleur par défaut du jeu, dans tous les biomes. Avec une installation, chaque biome donne la sienne |
| **Un bloc inondé dessine son eau contre sa propre forme** | le jeu masque la face d'eau qu'un escalier inondé couvre de sa propre géométrie ; ici elle reste, sous le modèle |
| **La solidité d'un voisin est approchée** | le jeu demande au MATÉRIAU d'un bloc s'il arrête l'eau ; on répond « opaque, ou un cuboïde qui a du volume ». Une torche ou un tapis comptent donc comme solides dans la moyenne d'un coin |
| **Le sens des textures d'eau n'a pas été vérifié au pixel contre le jeu** | la géométrie l'est (référence indépendante, 252 616 faces), les coordonnées de texture non : sur les côtés sud et ouest, le jeu retourne la texture de courant, pas nous — invisible sur une texture sans motif orienté |
| **Pas d'occlusion ambiante, pas de LOD** | le rendu est plat, et tout ce qui est résident est dessiné |
| **La découpe des lignes se refait à chaque image, au processeur** | ≈ 33 ns par segment : 0,33 ms pour 10 000 segments — les contours de 833 instances de composants — et 3,5 ms pour 100 000, plus leur envoi au GPU. La faire dans le shader de sommets (un segment par instance, découpé là où il se dessine) la rendrait gratuite, au prix d'un second exemplaire de l'algorithme, en WGSL |
| **La garde du `//move` décompresse chaque chunk d'arrivée** | pour lire son `Status` : un chunk à mi-génération compte comme absent, et on ne le sait qu'en l'ouvrant. Quelques pour cent d'une opération qui recompresse ces chunks de toute façon — pas mesuré. Le `Status` est écrit tôt par le jeu : n'inflater que le début de la charge suffirait, si la mesure le demande un jour |
| **Aucun chunk à mi-génération d'un VRAI monde n'a été lu** | la liste des statuts vient du code du jeu, 1.13 à aujourd'hui ; les fixtures réécrivent le `Status` d'un chunk fini (`tf_bench::avec_statut`). Un monde neuf ouvert par titiforge le vérifie : son bord doit reculer d'un ou deux chunks |
| **Pas de rendu indirect ni de HZB** | 2 appels de dessin suffisent aujourd'hui, 4 avec des fluides ; ils ne suffiront plus avec un remaillage partiel |
| **La queue des images de vol sur du bâti** | médiane 2,6 ms, 6 à 10 images sur 400 au-delà de 8 ms (`--example vol`) sous llvmpipe : ce sont les agrandissements de tampons GPU, qu'il copie sur le processeur. Sur un VRAI GPU, seul `Terrain` a été mesuré — zéro image au-delà de 8 ms (§ 6 bis) ; les lignes `Build`, celles qui portent la promesse pour Minefield, manquent encore |
| **La visée sous le curseur n'a été vue que par des captures** | le rayon, la visée figée, la pipette armée et la face attrapée sont testés dans l'état, et une capture (`--curseur`) montre le contour sous un pixel donné ; le suivi de la souris lui-même — et le « la souris est sur l'inspecteur » d'egui — vit dans la boucle de la fenêtre, derrière winit |
| **L'éclairage et les points d'intérêt après une édition n'ont jamais été vus EN JEU** | le jeu est chargé de rééclairer les chunks dont les blocs ont changé (`isLightOn` à 0, `Heightmaps` retiré) et de relire leurs points d'intérêt (`Valid` à 0 dans `poi/`) : ce sont ses propres mécanismes de chargement, mais personne ne les a encore regardés dans une vraie partie. Limite connue : une lumière qui DIMINUE de l'autre côté d'une frontière de chunk — une torche retirée contre un chunk non modifié — peut y rester, le voisin n'étant pas rééclairé |
| **Le suivi des entités n'a jamais été vu EN JEU** | tout est vérifié contre le FORMAT et contre les formules du jeu (placement d'un tableau, dessin d'un cadre), relu par un décodeur indépendant — mais personne n'a encore ouvert une partie après un `--copier-vers --tourner 90`. La règle la plus fragile est celle de l'objet d'un cadre AU SOL ou au PLAFOND, dérivée du code de rendu |
| **Ce qu'un vrai build Minefield porte comme entités n'est pas mesuré** | pas de vraie save dans l'environnement de travail. `recenser_entites` le dit en une commande : types, cadres au sol tournés, et ce que le moteur annoncerait comme approché |
| **Les entités d'avant 1.17 ne suivent pas** | dans un monde converti, un chunk jamais rechargé depuis porte encore ses entités sous `Level.Entities`, dans la région de BLOCS. Elles restent à leur place |
| **La pose d'un porte-armure n'est pas reflétée sous miroir** | annoncée comme approchée : il faudrait échanger bras et jambes gauches et droits, donc réécrire le compound au lieu de quelques octets |
| **Les tampons GPU ne rétrécissent jamais** | ils grandissent par moitiés et gardent leur pic : après un rechargement sur une zone plus petite, la mémoire GPU reste celle de la plus grande scène vue. Bornée, puisque la résidence borne les arènes — mais pas rendue |
| **L'atlas remonte ENTIER quand il change** | un état jamais vu l'allonge d'une couche, et le GPU reçoit toutes les couches et leurs mips. Rare une fois la séance chaude, mais c'est de l'O(atlas) là où l'O(couche) suffirait |
| **Aucun fichier produit par Litematica ou WorldEdit n'a encore été lu EN VRAI** | les lecteurs suivent leur code et sont éprouvés contre des fichiers construits comme eux les écrivent ; `--example lire -- <fichier>` le vérifie sur un vrai fichier en une commande |
| **Le `.schematic` d'avant 1.13 (MCEdit, Schematica) n'est pas lu** | il numérote ses blocs : il faudrait la table d'aplatissement du jeu. Il est refusé et NOMMÉ |
| **Les biomes d'un fichier ne sont pas repris** | le presse-papiers n'en porte pas ; le compte rendu le dit |
| **Un fichier d'une version plus RÉCENTE que le monde se colle quand même** | la fiche le dit en rouge (« fichier d'un Minecraft plus récent que ce monde ») ; ses blocs inconnus du jeu deviendraient de l'air au chargement, et les octets de ses coffres sont dans la forme de SA version. Rien n'est converti |
| **Le presse-papiers ne survit pas à la fermeture, ni à un changement de monde** | il vit dans le fil moteur, et ses états sont numérotés par l'interner de CE monde. Copier dans un monde et coller dans un autre passe donc par un fichier : exporter, changer de monde, importer |
| **Les souvenirs d'entités d'un `.litematic` ou d'un `.nbt` ne suivent pas** | le lit, la ruche, le poste de travail y sont dans le repère d'un monde inconnu : ils restent tels quels, comme les laisse Litematica lui-même, et le compte rendu les compte |
| **Les outils Composant et Coller, et la section ÉCHANGES, n'ont été vus que par des captures** | le moteur, le fil, l'état et les fiches sont testés, et la capture montre les fiches, les contours et le contour d'arrivée ; un clic sur leurs boutons, lui, ne l'est pas — il vit derrière winit, comme les autres boutons de l'inspecteur. Le glisser-déposer d'un fichier sur la fenêtre non plus |
| **Une pose se voit par son CONTOUR, pas par ses blocs** | une instance ou un collage pose son coin de plus petites coordonnées sur la case visée, et un contour ambre montre la boîte d'arrivée, tournée ; les blocs eux-mêmes n'apparaissent qu'après le clic. Ctrl+Z les retire |
| **Un mur à ossature tracé en figure porte un poteau à chaque marche** | les poteaux du cadre se posent à chaque sommet du tracé, et le polygone d'une figure en a un par marche : une tour ronde à ossature sort hérissée de poteaux. Les espacer le long d'une courbe demande que l'élément SACHE qu'il en est une — une version de plus du document des éléments. Sans cadre, rien ne se voit |
| **Pas d'arc** | cercle, ellipse et polygone régulier se tracent pour le mur, la dalle, le toit et le volume ; l'arc de SketchUp (deux bouts et un renflement) reste à écrire, par la même méthode — ses rangées, puis `polygone_des_rangees` |
| **Le filaire du toit ne se montre que pour un rectangle** | une emprise en figure pose le toit que le moteur calcule, mais l'aperçu debout pendant le tracé n'existe que pour quatre coins |
| **Changer de monde EN CLIQUANT n'a été vu par personne** | la séance, la scène (contre une ouverture directe), le moteur et l'accueil sont testés chacun ; la fenêtre, elle, n'a tourné que sous Xvfb, où l'on ne peut pas cliquer. La jonction de la coque (`ouvrir_monde`) attend un essai sur une vraie machine |
| **Le sélecteur de fichiers du système n'existe que sous Windows** | « Parcourir… » (accueil, import, dossier d'export) ouvre le dialogue de Windows, dans son fil ; ailleurs il faudrait GTK ou un portail D-Bus, et le bouton ne s'affiche pas — on colle un chemin ou on GLISSE le dossier sur la fenêtre. Le chemin que le dialogue rend est testé (il suit celui d'un chemin tapé) ; le dialogue lui-même a été compilé et passé à clippy pour la cible, pas ouvert sur Windows |
| **La boîte d'erreur de démarrage et la console de Windows n'ont pas été vues sur Windows** | l'application n'a plus de console derrière sa fenêtre ; une erreur qui empêche de démarrer s'affiche en boîte de dialogue (`MessageBoxW`), ou dans le terminal d'où l'on a lancé (`AttachConsole`). Compilé et passé à clippy pour la cible ; la logique qui décide quoi dire est testée, l'appel au système non |
| **Une séance ne voit pas le jeu changer la save PENDANT qu'elle est ouverte** | les données restent justes — une région écrite a quitté la copie, donc la prochaine opération relit la save — mais ce qui est À L'ÉCRAN date d'avant la partie jusqu'à son prochain remaillage. Et une région où la copie porte du travail, que le jeu change entre-temps, fait refuser l'écriture sans autre issue dans l'application que fermer et rouvrir (la séance est alors mise de côté) |
| **Pas de bouton « abandonner la copie de travail »** | tout annuler y revient, et une séance en conflit se met de côté d'elle-même ; mais on ne peut pas jeter d'un geste une séance qu'on ne veut plus. Les séances mises de côté ne s'effacent jamais seules |
| **Rien n'est forcé sur le disque** (`fsync`) | un arrêt du PROGRAMME ne perd rien ; une coupure de courant peut perdre les dernières actions. Et une action interrompue en plein milieu peut laisser la copie à moitié écrite, sans entrée de journal pour la défaire : la reprise le DIT (« … a été interrompue »), elle ne sait pas le réparer |
| **Le sélecteur ne cherche qu'en identifiants** | « oak st » trouve l'escalier de chêne, « escalier chêne » ne trouve rien. Les noms français sont dans `fr_fr.json`, que le launcher range parmi ses objets hachés (`assets/indexes/*.json`) et non dans le `.jar` ; ceux des `minefield:*` sont dans le pack du serveur |
| **Un état PARTIEL tapé se complète chez le jeu, pas ici** | `oak_stairs[facing=east]` part tel quel : le jeu remplit les propriétés manquantes par leurs défauts au chargement, mais notre rendu prend la PREMIÈRE variante déclarée pour ce qu'il ne sait pas, et la palette tient une clé différente de l'état complet que le jeu écrit — un `//replace` de l'état complet ne le verrait pas. Les défauts sont dans le code du jeu, pas dans le pack. Le sélecteur propose donc d'abord les états COMPLETS que le monde porte |
| **« Remplacer » vise un état EXACT** | WorldEdit remplace tous les états d'un bloc quand on n'en donne que le nom (`//replace oak_stairs …`) : c'est « Remplacer en gardant l'état » qui le fait ici, propriétés gardées quand l'arrivant les déclare. « Remplacer » reste au masque d'état ; un bloc tapé SANS état y est signalé — d'après les états que la scène a RENCONTRÉS, donc pas ceux d'une partie jamais chargée — et un bouton passe à l'autre opération |
| **La coque donne-t-elle bien ses règles au moteur ?** | le moteur, les règles et leur dérivation en fond sont testés ; l'appel qui les relie dans la fenêtre (`coque.rs`, au lancement et au changement de monde) ne l'est pas — il vit derrière winit |
| **La garde du clavier n'a pas de test** | elle vit dans le gestionnaire d'événements de la fenêtre (`coque.rs`), derrière winit |
| **Blocs hors pack** | 0,9 % sur Mosslorn (`reinforced_deepslate`, `mud`, `sculk`…) : un codex d'époque 1.18 ne connaît pas le 1.20. C'est pourquoi lire l'installation de l'utilisateur vaut mieux qu'un catalogue préparé |

Et une limite de méthode : **les temps de rendu sont mesurés sur un
rastériseur logiciel** et ne valent rien — sauf le vol de `Terrain`, passé une
fois sur un vrai GPU (§ 6 bis). Les comptes — quads, poses, appels de dessin,
octets — sont transposables ; les millisecondes, non.

### Le remaillage, et ce qu'il a appris

```bash
TF_PACK=<pack> cargo test -p tf-app --test chantier mesurer -- --nocapture
TF_PHASES=1 TF_PACK=<pack> cargo test -p tf-app --test chantier mesurer_les_deux -- --nocapture
```

| | avant | après | |
|---|---:|---:|---|
| Décoder UNE section d'une région bâtie | 17,5 ms | **0,2 ms** | × 87 |
| Remaillage après une opération de 3 blocs (zone de 64 chunks) | 30,7 ms | **4,4 ms** | × 7 |

**Le gain n'est pas venu d'où je l'avais mis.** J'ai écrit le remaillage
incrémental — ne remailler que les sections touchées plus une case de
débordement — et mesuré **× 1,1**. La découpe par phases a dit pourquoi :
18 ms sur 18,3 partaient dans la RELECTURE, 0,2 dans le maillage que je venais
d'optimiser. C'est le piège n° 1 du dépôt, à la lettre.

La relecture coûtait cher pour deux raisons, et toutes deux pèsent aussi sur le
CHARGEMENT :

- **`sections_de` inflatait chaque chunk AVANT de filtrer.** Une région bâtie
  porte 256 chunks : lire une section en décompressait 256. L'index donne les
  coordonnées sans rien décompresser.
- **La HAUTEUR de la sélection était ignorée.** Lire une section décodait
  toutes celles de son chunk, biomes compris — vingt-quatre pour une sur un
  monde 1.18.

Après quoi le poids s'est déplacé une fois de plus, et c'est écrit dans les
trous : les arènes GPU se reconstruisent en entier, 3,5 ms sur 4,4. Sous le
budget de 8 ms de la phase 5, donc pas encore le bon combat.

**Et une mesure qui a servi à NE PAS écrire du code.** Un état que l'atlas ne
connaît pas force un rechargement complet — j'allais rendre l'atlas
extensible. Mesuré d'abord : le pack coûte 540 ms *une fois*, et le
rechargement d'une zone de 64 chunks **31 ms**, une fois par type de bloc et
par séance. Ça ne vaut pas un atlas incrémental aujourd'hui ; ça le vaudra
quand la résidence sera pilotée par la caméra, parce qu'alors de nouveaux états
arriveront en volant. La mesure dit quand, pas seulement combien.

```bash
TF_PACK=<pack> cargo test -p tf-app --test chantier mesurer_le_rechargement -- --nocapture
```

---

## 8. Rejouer

```bash
cargo test --workspace
cargo clippy --workspace --all-targets
cargo bench  -p tf-ops -p tf-mesh -p tf-bench

# avec le pack réel du serveur (rien n'est copié dans le dépôt)
TF_PACK=../titisite/public/codex cargo test -p tf-assets --test codex_reel -- --nocapture
cargo run --release -p tf-blocks --example deriver -- ../titisite/public/codex

# avec une VRAIE save — ni l'un ni l'autre n'écrit dans la save
cargo run --release -p tf-ops    --example verite_terrain  -- D:\monde minecraft:dirt
cargo run --release -p tf-assets --example recenser_monde  -- D:\monde %APPDATA%\.minefield_1_18
cargo run --release -p tf-render --example capture         -- %APPDATA%\.minefield_1_18 vue.png 1600 --monde D:\monde --zone "4,7,10,12"

# copier, tourner, coller — sans --ecrire, la save n'est pas touchée
cargo run --release -p tf-ops --example editer -- D:\monde --sel "0,60,0,31,90,31" --copier-vers "64,0,64" --tourner 90 --pack %APPDATA%\.minefield_1_18
cargo run --release -p tf-ops --example editer -- D:\monde --sel "0,60,0,31,90,31" --deplacer "64,0,0"
cargo run --release -p tf-ops --example editer -- D:\monde --sel "0,60,0,31,90,31" --empiler 5 est
```

Les outils acceptent trois formes d'assets, reconnues au CONTENU : un codex
extrait, un pack (dossier ou `.zip`), ou une **installation de launcher**
(`versions/` + `resourcepacks/` + `server-resource-packs/`). Le critère de
détection d'une installation est la présence de `versions/`, jamais le nom —
un serveur a son propre launcher.

**Une commande par ligne** : PowerShell ne connaît pas la continuation `\` d'un
shell Unix, et il faut les guillemets autour de `--zone` et `--sel`.

### Toutes les orientations, le toit et le texte en formes

```bash
cargo test -p tf-ops --test lissage_formes --test toits
TF_PACK=../titisite/public/codex cargo test -p tf-ops --test lissage_formes -- --nocapture
cargo test -p tf-app --test lissage_formes --test gestes --test chemin --test texte --test outils
```

La consigne : « oui, toutes les orientations — et continue l'ajout des blocs
Minefield dans les autres modes, par exemple le toit ».

- **Une forme au huitième près** (`Forme::Huitiemes`, `huitiemes.rs`) : ses
  cases, et le masque de celles du bord. Chaque méthode de `Forme` lit les
  cases ; la symétrie permute les bits par la partie linéaire de l'image, et
  l'union de deux formes réunit leurs huitièmes.
- **L'outil Forme et le Chemin rond** l'échantillonnent au centre de chaque
  huitième, sur la forme CONTINUE (`ReglageForme::contient_point`, même
  coque, même base ouverte), et seulement pour les cases du bord et leurs
  voisines (`gestes::habiller_le_bord`). Un cube n'a aucun bord à juger ;
  une sphère et un tube sont symétriques au huitième près, croisés case par
  case à leurs miroirs ; un point au centre d'une case se juge comme la
  case, pleine, creuse ou ouverte. Une route à plat garde l'habit de son
  seul dessus : au huitième, son dessous creuserait le terrain qu'elle
  épouse.
- **L'habilleur** (`Habilleur`) : la forme la plus proche dans la famille
  de TOUTES les orientations — escaliers retournés mesurés sur le serveur
  (`half=top`, cinq formes par direction, ajoutées au pack des tests et
  croisées au codex) —, la règle du jeu pour les escaliers, puis les crans.
  Mesuré sur le pack du serveur avant les crans (un test temporaire, puis
  la capture) : **28 à 30 huitièmes perdus par toit à croupe, 16 cases
  vidées aux pointes**, et le ciel visible à travers l'arêtier ; après :
  **zéro** sur les trois formes et les huit pentes, et l'arêtier d'une
  croupe à 45° porte **28 escaliers en coin extérieur** à côté de 196
  droits — ce que pose le toit d'escaliers classique.
- **Le toit en formes** (`Toit::huitiemes`, `HabitToit`) : les rangs du
  toit d'escaliers, par les MÊMES fonctions, sur une grille deux fois plus
  fine ; la couche d'une demi-colonne est `2·base + ⌊(r − 2·débord)·pente/2⌋`.
  À 45°, ses cases sont exactement celles du toit d'escaliers ; à une pente
  de 1, des dalles du bas et du haut en alternance ; raide, chaque colonne
  d'un tenant et collée à sa voisine d'aval. Sur le codex du serveur, une
  croupe de 13 × 18 : **dalles seules** à la pente 1, **dalles et
  escaliers** à 2, **quarts de bloc Minefield** dès 3, du plein à 5 — pour
  la pierre, l'épicéa et la pierre taillée. La famille est FIGÉE dans le
  type (`FamilleFigee`) : le rendu reste pur ; le document passe en version
  4, se relit au bit près, se refuse tronqué à chaque longueur, et un habit
  forgé (bit de genre inconnu, compte démesuré) ne se lit pas.
- **Le texte au demi-bloc** : le même texte rastérisé deux fois plus fin ;
  chaque demi-case est un quart de la face d'un bloc sur toute son
  épaisseur, du bon côté de chaque axe (la droite d'un texte lu du nord est
  −X). Quatre demi-cases font exactement la case du texte au bloc, sur un
  mur, un sol et en gravure. Graver reste au bloc : il faudrait retailler
  la matière visée, pas poser celle qu'on tient.

Les captures (`cap6/`) sont faites sur une copie du monde de démonstration
par un programme jetable, retiré avant le commit : quatre maisons, un
deux-pans à la pente 1 en épicéa, un à 45° en pierre taillée, une croupe à la
pente 3 en pierre avec ses quarts, un deux-pans à la pente 5 en chêne noir.
