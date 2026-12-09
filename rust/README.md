# Clotho

Repère les moments forts d'une vidéo et les exporte en montage. Version Rust en ligne de commande, sans dépendance Rust : elle s'appuie sur `ffmpeg` et `ffprobe`, qui doivent être installés.

## Compilation

```
cargo build --release
```

L'exécutable est dans `target/release/clotho`.

## Utilisation

```
clotho video.mp4                                  # liste les 5 meilleurs extraits de 10 s
clotho video.mp4 -p action -n 8 -l 15             # profil, nombre et durée
clotho video.mp4 --csv minutages.csv -o montage.mp4
clotho video.mp4 --voix 100 --mouvement 0         # poids personnalisés
```

Options : `-p/--profil`, `-n/--extraits`, `-l/--duree`, `--vol`, `--sursauts`, `--voix`, `--mouvement`, `--plans`, `--image`, `--sans-silences`, `--bords`, `--repartir`, `--csv`, `-o/--sortie`. `clotho --aide` les décrit.

Profils : `equilibre` (défaut), `action`, `paroles`, `fete`, `voyage`.

## Comment les extraits sont choisis

Chaque seconde reçoit une note pondérée à partir de six critères : volume, sursauts sonores, voix probable, mouvement, changements de plan, image colorée et contrastée. Les passages presque noirs sont pénalisés. Le programme garde les fenêtres les mieux notées sans chevauchement, ignore celles qui valent moins de 15 % de la meilleure, puis cale les coupes sur les silences proches (à 2 s près au plus).

## Limites

- Il ne comprend ni les paroles ni le sens des scènes. La détection de voix est une estimation.
- Le montage est ré-encodé en H.264/AAC.
- Les vidéos de plus de 15 minutes sont analysées par pas de plus d'une seconde.

## Tests

```
cargo test
```
