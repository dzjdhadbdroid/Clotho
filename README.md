# Clotho

Repère les moments forts d'une vidéo (son, mouvement, changements de plan) et les exporte en montage. Tout se passe sur votre ordinateur : la vidéo n'est envoyée nulle part.

## Windows : application à double-clic

1. Ouvrez la page **Releases** de ce dépôt et téléchargez `Clotho.exe`.
2. Double-cliquez dessus. Au premier lancement, Clotho télécharge ffmpeg tout seul (une seule fois, environ 100 Mo), puis s'ouvre.
3. Déposez une vidéo dans la fenêtre, choisissez un profil (Équilibré, Action, Paroles, Fête, Voyage), ajustez les réglages si besoin, puis cliquez sur Exporter.

Windows peut afficher « Windows a protégé votre ordinateur », car l'application n'est pas signée. Cliquez sur « Informations complémentaires » puis « Exécuter quand même ».

Pour fabriquer `Clotho.exe` : onglet **Actions**, workflow « Publier Clotho », bouton **Run workflow**. GitHub compile l'application et crée la release.

## Version web

Ouvrez [`index.html`](index.html) dans Chrome, Edge ou Firefox. Rien à installer.

## Comment les extraits sont choisis

Chaque seconde reçoit une note à partir de six critères pondérés : volume, sursauts sonores, voix probable, mouvement, changements de plan, image colorée et contrastée. Les meilleures fenêtres sont gardées sans chevauchement, et les coupes sont calées sur les silences proches.

## Limites

- L'application ne comprend ni les paroles ni le sens des scènes.
- Le montage est ré-encodé en H.264/AAC.

## Dossiers

- `app/` : l'application Windows (Rust, fenêtre egui).
- `rust/` : le moteur d'analyse partagé et une version en ligne de commande.
- `index.html` : la version web.
