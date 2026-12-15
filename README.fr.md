<p align="center"><img src="assets/logo.svg" width="120" alt="Logo Darling" /></p>

# Darling

> **Note:** this translation predates Darling's installers, Windows support, deep team and learning loop. The [English README](README.md) is current.

Un assistant de bureau natif pour Linux, avec une interface HUD et un vrai contrôle de la machine. Dites **« Hey Darling »** depuis n'importe où. Construit avec Tauri 2 : un backend Rust dans la vue WebKit système, pour un démarrage rapide et une faible mémoire.

[![CI](https://github.com/kingjethro999/darling/actions/workflows/ci.yml/badge.svg)](https://github.com/kingjethro999/darling/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kingjethro999/darling?label=version)](https://github.com/kingjethro999/darling/tags)

**Lire ceci en :** [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (BR)](README.pt.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh.md) · [Русский](README.ru.md)

![HUD Darling](assets/readme-hud.png)

## Ce qu'il fait

- **Mot d'éveil et voix.** « Hey Darling » est détecté sur l'appareil (modèles openWakeWord sur ONNX Runtime ; aucun audio ne quitte la machine tant que vous ne l'avez pas dit). Tout ce que vous dites juste après la phrase d'éveil est conservé, et l'écoute s'arrête quand vous arrêtez de parler. Ctrl+Alt+Espace démarre aussi l'écoute.
- **Il répond à voix haute.** Les réponses sont prononcées dès qu'elles sont terminées — une requête vocale par réponse, pour respecter le quota gratuit de voix cloud — via Fish Audio par OpenRouter, avec la voix système (`spd-say`) en secours automatique. Il existe trois voix (féminine, masculine, amicale). Changez-les dans les Réglages, ou dites simplement « switch to the male voice ».
- **Il contrôle le bureau.** Il peut ouvrir, concentrer, fermer et disposer les applications et fenêtres ; régler le volume, la luminosité et le silence ; contrôler les lecteurs multimédias ; gérer le Wi-Fi, le Bluetooth, les minuteurs, les notifications et le presse-papiers ; taper du texte et appuyer sur des touches ; ouvrir des fichiers et des URL ; verrouiller, suspendre ou redémarrer.
- **Tâches d'administration.** Il peut installer des paquets, lancer des mises à jour et modifier les réglages système avec sudo. Vous le déverrouillez avec votre mot de passe, et chaque commande nécessite toujours votre approbation.
- **Il voit et cherche.** Il peut lire votre écran via une capture envoyée à un modèle de vision, et chercher sur le web via Tavily.
- **Composeur centré.** Une pastille flottante au centre en bas (micro, saisie, bascule vocale, envoi) — le seul endroit évident pour parler ou taper, dans tous les états de la fenêtre.
- **Télémétrie en direct.** CPU, mémoire, disque, réseau, batterie, volume et luminosité, avec des curseurs que vous pouvez faire glisser directement.

## Comment il évite les erreurs

| Couche                 | Ce qu'elle fait                                                                                                                                                                                                                                                                                                                                    |
| ---------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Outils vérifiés        | Chaque action relit l'état du système ; par exemple le volume après réglage ou si la fenêtre est réellement apparue. Le modèle ne peut prétendre au succès que si le résultat indique `ok: true`.                                                                                                                                                  |
| Feuille d'autorisation | Les commandes d'administration (sudo), la fermeture de fenêtres, l'écriture de fichiers, l'arrêt de processus, les commandes shell non-l lecture seule, l'extinction des radios et les actions d'alimentation nécessitent votre approbation. La feuille refuse après 90 secondes sans réponse.                                                     |
| Blocages absolus       | Des commandes comme `rm -rf /`, `mkfs`, `dd` vers des disques, les bombes fork et `curl \| sh` ne sont jamais exécutées, même avec sudo, même si approuvées.                                                                                                                                                                                       |
| Mot de passe sudo      | Demandé au démarrage de Darling et vérifié avec `sudo -v`. Il n'est conservé qu'en mémoire (mis à zéro à la libération) et transmis à `sudo` via un aide askpass privé. Il n'est jamais écrit sur disque, jamais placé sur une ligne de commande, et jamais envoyé à l'IA. Il est oublié quand Darling se ferme ou quand vous cliquez le bouclier. |
| Chemins sensibles      | Lire `.ssh`, `.env`, les trousseaux ou les profils de navigateur nécessite une approbation, car le contenu serait envoyé au fournisseur d'IA.                                                                                                                                                                                                      |
| Voie rapide locale     | Des commandes sans ambiguïté comme « volume 30 », « mute », « next song », « open firefox » ou « lock » s'exécutent en local en environ 100 ms, sans modèle.                                                                                                                                                                                       |
| Bascule de fournisseur | Il essaie d'abord Groq, puis Gemini, NVIDIA et OpenRouter. Il ne change de fournisseur qu'avant l'affichage de tout texte.                                                                                                                                                                                                                         |
| Journal d'audit        | Chaque action est enregistrée dans `~/.local/share/darling/actions.log`.                                                                                                                                                                                                                                                                           |

## Installation

Paquets système (une seule fois) :

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev gstreamer1.0-plugins-good wmctrl xdotool ffmpeg
```

Les clés sont lues depuis `.env` dans ce dossier, ou depuis `~/.config/darling/.env` pour une installation packagée :

| Variable                                                 | Utilisée pour                                                   |
| -------------------------------------------------------- | --------------------------------------------------------------- |
| `GROQ_API_KEY`, `GROQ_MODEL`                             | Cerveau principal et transcription vocale (requis pour la voix) |
| `GEMINI_API_KEY`, `NVIDIA_API_KEY`, `OPENROUTER_API_KEY` | Cerveaux de secours ; OpenRouter fournit aussi la voix          |
| `TAVILY_API_KEY`                                         | Recherche web                                                   |
| `DARLING_TTS`                                            | `cloud` (par défaut), `system` (spd-say) ou `off`               |

Votre nom, votre voix et vos bascules sont sauvegardés dans `~/.config/darling/prefs.json`. Le mot de passe n'y est jamais enregistré, ni ailleurs.

Les modèles de mot d'éveil se trouvent dans `assets/` (`melspectrogram.onnx`, `embedding_model.onnx`, `hey_darling.onnx` + `.data`) et sont inclus dans les builds de release.

## Exécution

```bash
npm install
npm run dev        # développement, avec rechargement à chaud du HUD
npm run build      # .deb de release dans target/release/bundle/deb/
npm test           # tests unitaires Rust + vérification de types TypeScript
cargo run -p jarvis-core --example smoke -- "what's my battery?"   # cerveau + outils, sans UI
```

`.cargo/config.toml` compile les dépendances C avec `gcc-13`. Le GCC 15 de cette machine émet un assembleur que binutils 2.42 d'Ubuntu 24.04 ne peut pas lire.

## Touches

| Touche              | Action                                         |
| ------------------- | ---------------------------------------------- |
| « Hey Darling »     | Parler, mains libres                           |
| Ctrl+Alt+Espace     | Parler (réappuyer pour arrêter plus tôt)       |
| Ctrl+Alt+D          | Afficher ou masquer Darling                    |
| Entrée / envoi      | Envoyer le message saisi                       |
| `/`                 | Concentrer la barre de commande                |
| Échap               | Arrêter la voix ou annuler la requête en cours |
| ↑ / ↓               | Commandes précédentes                          |
| Ctrl+Entrée / Échap | Approuver / refuser une autorisation           |

Fermer la fenêtre la masque dans la zone de notification. Quittez depuis le menu de la zone de notification.

## Arborescence

```
crates/jarvis-core   cerveau, outils, sécurité, sudo, voix, mot d'éveil, capture d'écran — sans UI, entièrement testable
src-tauri            fenêtre, zone de notification, raccourcis, boucle d'éveil, pont IPC
ui                   HUD (TypeScript, réacteur canvas, mouvement à ressorts — sans framework)
assets               logo (SVG + icônes exportées), modèles de mot d'éveil
scripts/             incrémenteur de version utilisé par le hook de commit (+ tests)
.githooks/           hooks git versionnés (activer via scripts/setup-hooks.sh)
```

## Développement

```bash
./scripts/setup-hooks.sh   # une seule fois : chaque commit incrémente VERSION (voir ci-dessous)
npm run ui:dev             # HUD seul dans un navigateur (backend simulé, port 1420)
```

Vérifications qui doivent rester vertes : `npm test`, `cargo fmt --check`, et
`python3 scripts/version_bump.py --check` (toutes les versions en miroir synchronisées).
Le fichier `CLAUDE.md` est l'accord de travail complet pour agents et humains —
architecture, modèle de sécurité et règles de commit inclus.

## Versionnage et releases

`VERSION` à la racine du repo est la seule source de vérité, et **chaque commit
l'incrémente d'un pas** automatiquement (hook pre-commit -> `scripts/version_bump.py`,
miroir dans les configs Cargo, npm et Tauri) :

- le patch passe à 9 : `0.0.9 -> 0.1.0`
- le mineur passe à 99 : `0.99.9 -> 1.0.0`
- ainsi le commit 1 est `v0.0.1` et le commit 10 est `v0.1.0`

Les tags sont créés manuellement aux jalons ; pousser un tag `v*.*.*` lance le workflow
Release, qui construit le `.deb` et publie une release GitHub. Règles complètes :
[`CLAUDE.md`](CLAUDE.md#versioning-the-rules--follow-exactly).

## Contribuer

Voir [`CONTRIBUTING.md`](CONTRIBUTING.md) pour l'installation, la convention de commits granulaires
et la checklist de PR. Signalements de sécurité : [`SECURITY.md`](SECURITY.md).

## Licence

MIT — voir [`LICENSE`](LICENSE).
