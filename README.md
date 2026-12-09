# Clotho

Application web qui repère les moments forts d'une vidéo et permet de les exporter en montage.

Tout se passe dans le navigateur : la vidéo n'est envoyée nulle part.

## Utilisation

Ouvrez `index.html` dans Chrome, Edge ou Firefox, déposez une vidéo, choisissez un profil (Équilibré, Action, Paroles, Fête, Voyage), ajustez les réglages, puis cliquez sur Exporter.

## Comment les extraits sont choisis

Chaque seconde reçoit une note à partir de six critères pondérés : volume, sursauts sonores, voix probable, mouvement, changements de plan, image colorée et contrastée. L'application garde les fenêtres les mieux notées, sans chevauchement, et peut caler les coupes sur les silences.

## Limites

- Elle ne comprend ni les paroles ni le sens des scènes.
- Le montage est enregistré en temps réel, onglet affiché.
- Au-delà d'environ 700 Mo, seule l'image est analysée.

## Version Rust

Une version en ligne de commande, écrite en Rust, est dans le dossier [`rust/`](rust/). Elle s'appuie sur `ffmpeg` et reprend les mêmes critères et profils. Voir [`rust/README.md`](rust/README.md).
