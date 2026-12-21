# L'interface de titiforge — la cible, et ce qui est fait

## La consigne

Donnée par l'utilisateur, à la reprise : une interface **moderne, aux couleurs
sobres, type Apple ou comme son site** ; l'application **sur le modèle
d'Axiom**, « juste avec un meilleur moteur » ; la partie **dessin sur le modèle
de Revit ou de SketchUp**.

Ce document dit ce que ces trois phrases veulent dire ici, ce qui est fait, et
dans quel ordre vient le reste. Il ne décide rien du moteur : tout ce qui suit
est de la coque (`crates/tf-app`).

## 1. L'habit — fait

Tout vit dans `src/habit.rs`, installé par les DEUX hôtes (la fenêtre et la
capture) par la même fonction : une capture habillée autrement que la fenêtre
serait une image fausse de ce qu'on livre.

- **Deux thèmes**, choisis dans *Affichage › Thème*, parce que la consigne en
  nomme deux :
  - **Nuit — comme le site** : les jetons de `titisite/src/site/app.css` repris
    tels quels — noir violet, lignes lavande, accent `#C9A8E8`. Les fonds sont
    un peu plus opaques que sur le site : ici ils se posent sur une scène 3D
    claire, pas sur un fond de nuit.
  - **Graphite — comme Apple** : le mode sombre de macOS — gris neutres, bleu
    système. Sans dominante : la couleur des blocs se juge sans qu'un cadre
    violet la tire.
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
  et 4,3:1 devant un ciel clair.

## 2. La disposition d'Axiom — faite pour la charpente

Lu dans la documentation d'Axiom (`axiomdocs.moulberry.com`, à jour du
31/07/2025) : une barre de menus en haut, la fenêtre des OUTILS, celle de leurs
OPTIONS, une barre basse qui dit ce que font les touches, et des fenêtres
d'appoint (historique, palette, presse-papiers, vues…).

| Axiom | titiforge | État |
|---|---|---|
| *Main Menu Bar* (File, Edit, Select, View, Operations, Windows) | **Fichier**, **Édition**, **Affichage** | ✅ trois menus ; *Sélection*, *Opérations* et *Fenêtres* viendront avec ce qu'ils contiendront |
| Fenêtre *Tools* | le **rail d'outils** à gauche, par mode | ✅ |
| *Tool Options* | la carte **Outil** de l'inspecteur | ✅ |
| *Lower bar* : aides de touches, sélection, vitesse de vol | la **barre d'état** : ce que font les boutons, le message de la dernière action, la case visée, le plan de référence, l'état du moteur | ✅ — la vitesse de vol reste à mettre |
| *Style Editor* (thèmes) | *Affichage › Thème* | ✅ deux thèmes |
| *History* : la liste des opérations, le nombre de blocs de chacune, un clic pour revenir à un point | — | à faire. Le journal a déjà les entrées, leurs noms et leurs bornes ; il manque la fenêtre et le retour à un point |
| *Palette* : les 16 derniers blocs, des palettes nommées | le nuancier tient déjà les récents | à faire : une barre de blocs, comme la barre d'inventaire du jeu |
| *Clipboard*, *Blueprint Browser* (vignettes, étiquettes, dossiers) | presse-papiers, export et import des formats d'échange | à faire : des vignettes rendues par la scène |
| *Views* : des points de vue nommés | — | à faire |
| Sélections *Magic*, *Box*, *Freehand*, *Lasso* ; Ctrl+F remplir, Ctrl+R remplacer, Ctrl+C/X/J, Suppr, Entrée ; le *gizmo* qui déplace | la boîte à deux coins, le pousser-tirer | à faire : baguette magique, lasso, gizmo de déplacement, et ces raccourcis |
| Pinceaux (*Sculpt*, *Paint*, *Smooth*, *Extrude*… avec forme et rayon) | les opérations sur une sélection | à faire : des pinceaux, avec un aperçu local avant d'écrire |
| Une lettre par outil (B, M, N, L…) | — | à faire, en évitant ZQSD et WASD, qui volent |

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

## 3. La Conception, à la Revit et à la SketchUp — à faire

SketchUp a donné le pousser-tirer, l'inférence qui DIT à quoi elle accroche, et
les composants (définition + instances) : ils existent. Revit apporte ce qui
manque pour CONCEVOIR un bâtiment plutôt que de le sculpter — des éléments
TYPÉS, posés sur des NIVEAUX. Dans l'ordre :

1. **Les niveaux** (Revit). Des plans nommés — « Rez-de-chaussée, y = 64 »,
   « Étage 1, y = 69 ». Le plan de référence en est le premier : on dessine SUR
   un niveau, et la hauteur d'un mur va d'un niveau au suivant.
2. **La saisie chiffrée** (la boîte « Mesures » de SketchUp, les cotes
   temporaires de Revit) : taper « 12 » pendant un tracé ou un tirage, et
   obtenir 12 blocs.
3. **Les murs et les sols typés** (Revit). Un TYPE de mur = un motif de blocs
   (un cadre en rondins, un remplissage de planches), une épaisseur, une
   hauteur. On trace une polyligne sur le niveau ; l'instance garde ses
   paramètres, donc changer le type redessine tous les murs de ce type. C'est
   exactement ce que la couture `params` du journal a été posée pour permettre :
   une opération REJOUABLE depuis ses paramètres.
4. **Lignes et rectangles** (SketchUp) sur le niveau, que le pousser-tirer
   transforme en volumes.
5. **Propriétés de TYPE et d'INSTANCE**, et un **navigateur de projet** (les
   niveaux, les vues, les composants — les *familles* de Revit).
6. **Toits** depuis une emprise (pignon, croupe) et **ouvertures** — portes et
   fenêtres posées DANS un mur, qui le percent.
7. **Les vues en plan** : une vue du dessus, orthographique, par niveau.

## 4. L'ordre proposé

1. **Les fenêtres d'Axiom qui n'attendent que leur dessin** : historique,
   barre de blocs, raccourcis de sélection. Le moteur a déjà tout.
2. **Niveaux et saisie chiffrée** — la fondation de la Conception.
3. **Murs et sols typés.**
4. **Sélections d'Axiom** (baguette, lasso) et le gizmo de déplacement.
5. **Pinceaux** avec aperçu local.
6. **Toits, ouvertures, vues en plan.**

Les phases du rendu (`docs/ROADMAP.md`, phase 8) continuent à côté : elles ne
touchent pas à la coque.

## 5. Ce qui ne change pas

- Les formulaires d'opération se GÉNÈRENT depuis les descripteurs du moteur :
  l'habit change leur allure, pas leur origine.
- `etat.rs` décide, `interface.rs` dessine : un rail, une carte ou une barre
  n'ont aucune logique à elles.
- La capture reste la vérification : `--theme graphite` la prend dans l'autre
  thème.
