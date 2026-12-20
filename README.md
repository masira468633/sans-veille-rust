# Sans Veille

Petite app Windows en Rust (zéro dépendance externe) qui empêche l'écran de s'éteindre et le PC de se mettre en veille tant qu'elle est active.

![Aperçu de Sans Veille](docs/screenshot.png)

## Utilisation

- Lancer `sans-veille.exe` (ou `cargo run --release`).
- Bouton **Activer** (ou touche Espace / Entrée) : protection active. Selon l'option, l'écran reste allumé et/ou le PC ne se met plus en veille, même écran verrouillé (Win+L).
- Interrupteur **Garder l'écran allumé** :
  - activé (défaut) → écran allumé + veille système bloquée (`ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED`) ;
  - désactivé → seul le PC est gardé éveillé, l'écran peut s'éteindre normalement (`ES_SYSTEM_REQUIRED`).
  Le changement s'applique immédiatement, même protection active.
- **Minuteur** (− / +) : `Illimité`, puis 5, 10, 15… 60 min, 1 h 15… 3 h, puis jusqu'à 12 h par pas plus larges. À la fin du délai, la protection est relâchée automatiquement (l'app reste ouverte, repasse **INACTIF** et affiche « Minuteur terminé ») ; l'écran redevient normal.
- Bouton **Désactiver** : le comportement normal revient.
- Fermer la fenêtre : la mise en veille est rétablie automatiquement.
- Icône : soleil blanc sur carré bleu dégradé (16 à 256 px), embarquée dans l'exe (Explorer, barre des tâches, barre de titre).

## Build

```powershell
cargo build --release
# → target\release\sans-veille.exe (~292 Ko)
```

- Toolchain : `stable-x86_64-pc-windows-gnu`, aucun crate.
- `build.rs` empaquette `assets/icon-*.png` dans une section PE `.rsrc` en générant un petit objet COFF (relocations `ADDR32NB` résolues par le linker) — pas besoin de `windres`/`rc`.
- Pour régénérer les icônes (optionnel, nécessite Python + Pillow) : `python tools/make_icon.py`.

## Fonctionnement

- `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED [| ES_DISPLAY_REQUIRED])` à l'activation, `SetThreadExecutionState(ES_CONTINUOUS)` pour relâcher.
- Aucune modification du registre, aucun droit admin, aucun réglage d'alimentation persistant : dès que le processus s'arrête, la veille redevient normale.
- Fenêtre **redimensionnable** (poignées + bouton maximiser), **s'ouvre directement à la largeur minimale** : 300×394 logique (450×591 px à 150 %), imposée via `WM_GETMINMAXINFO` pour la largeur (300 mini) et la hauteur (394 mini) : la carte de réglages s'étire en largeur, les commandes restent ancrées à droite, le bloc de contenu est centré verticalement si la fenêtre est plus haute. Coins arrondis désactivés une fois maximisée.
- UI Win32/GDI dessinée à la main (double buffer, DPI-aware per-monitor v2, `WM_DPICHANGED`), titre sombre + coins arrondis Win11 via DWM.
- Empreinte mesurée : exe ~292 Ko, ~1,7 Mo de mémoire privée, ~11 Mo de working set.

## Licence

MIT — voir [LICENSE](LICENSE).
