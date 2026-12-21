# Les polices de la coque

Embarquées dans l'exécutable (`include_bytes!`, `src/habit.rs`). Pretendard
et Space Mono le sont **non modifiées** : ni sous-ensemble, ni conversion. La
licence de Pretendard réserve son nom (« Reserved Font Name Pretendard ») :
une version retaillée devrait en changer, donc on embarque le fichier tel que
publié. Seule la police d'icônes est retaillée — sa licence, MIT, le permet
(plus bas).

| Fichier | D'où | Licence |
|---|---|---|
| `Pretendard-Regular.otf`, `Pretendard-SemiBold.otf` | paquet npm `pretendard` 1.3.9, `dist/public/static/` | SIL OFL 1.1 — `OFL-Pretendard.txt` |
| `SpaceMono-Regular.ttf` | dépôt `google/fonts`, `ofl/spacemono/` | SIL OFL 1.1 — `OFL-SpaceMono.txt` |
| `Phosphor-icones.ttf` | crate `egui-phosphor` 0.7.3, `res/Phosphor.ttf`, retaillée | MIT — `LICENCE-Phosphor.txt` |

Pourquoi celles-là :

- **Pretendard** est dessinée pour se lire comme la police système d'Apple
  (sa partie latine vient d'Inter, la police de texte du site), et elle couvre
  le hangeul : un nom de monde en coréen s'affiche au lieu de carrés.
- **Space Mono** est la police des petites étiquettes et des nombres du site
  (`--font-mono`) : les titres de section et les coordonnées de la coque la
  reprennent.

Les icônes : **Phosphor** (licence MIT — `LICENCE-Phosphor.txt`), dont la
crate `egui-phosphor` 0.7.3 fournit les noms. Celle-là est RETAILLÉE, ce que
la licence MIT permet : `Phosphor-icones.ttf` ne garde que la zone privée
d'Unicode (U+E000–F8FF), où vivent les icônes. La police d'origine porte aussi
l'espace, le tiret et les lettres de ses ligatures, et Pretendard a 382
glyphes dans la zone privée, dont 145 aux codes des icônes : sans retaille,
l'une écrase les lettres ou l'autre les icônes. Réduite, elle passe en tête de
chaque famille sans prendre la place d'un seul caractère. Rejouer :

```
pyftsubset egui-phosphor-0.7.3/res/Phosphor.ttf --unicodes="U+E000-F8FF" \
    --layout-features='' --output-file=Phosphor-icones.ttf
```

Empreintes SHA-256 de ce qui est commité :

```
3ffbacde6ab8411f1d2db54bb9b1f0b3ee2a738932033722cf0388c06aed1c93  Pretendard-Regular.otf
c89bc43027dc7cde5726e96223376f8eec09302b2fc1f8147fd5b57cfc376118  Pretendard-SemiBold.otf
95837e182baeeada83368f7748db28357f0a1b75c6b84ff7065b5edf933c8e18  SpaceMono-Regular.ttf
8b9a3b627af9f18b6df516617e9009a4339ee9284ee6fb3d6ac1088f0902e2de  Phosphor-icones.ttf
```
