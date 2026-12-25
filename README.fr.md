<p align="center"><img src="assets/logo.svg" width="120" alt="Logo de Darling" /></p>

# Darling

**Un assistant de bureau qui se développe tout seul, créé par [King Jethro](https://github.com/kingjethro999).** Il transforme ce qu'il apprend en compétences, corrige ces compétences quand elles se révèlent fausses et garde une image de qui vous êtes d'une session à l'autre. Dites **« Hey Darling »** depuis n'importe où : il agit sur votre ordinateur avec des outils vérifiés, vous répond à voix haute et confie les gros travaux à une équipe de modèles d'IA qui planifie, exécute et relit le travail.

[![CI](https://github.com/kingjethro999/darling/actions/workflows/ci.yml/badge.svg)](https://github.com/kingjethro999/darling/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kingjethro999/darling?label=version)](https://github.com/kingjethro999/darling/releases)

**Lire en :** [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (BR)](README.pt.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh.md) · [Русский](README.ru.md)

![HUD de Darling](assets/readme-hud.png)

## Installation

**Linux** (Ubuntu/Debian, GNOME sous X11) :

```bash
curl -fsSL https://raw.githubusercontent.com/kingjethro999/darling/main/install.sh | bash
```

**Windows** 10/11 (PowerShell) :

```powershell
irm https://raw.githubusercontent.com/kingjethro999/darling/main/install.ps1 | iex
```

**macOS** (Apple silicon) : téléchargez `Darling_<version>_aarch64.dmg` depuis les [Releases](https://github.com/kingjethro999/darling/releases), glissez Darling dans Applications et, la première fois, ouvrez-le par clic droit → **Ouvrir** (l'app n'est pas encore signée). Installez FFmpeg pour le micro avec `brew install ffmpeg`. macOS vous demandera d'autoriser le micro, l'Accessibilité (contrôler l'ordinateur), l'Automatisation (contrôler d'autres apps) et l'Enregistrement de l'écran (lire l'écran) la première fois que Darling en a besoin.

Vous débutez ? Le **[guide d'installation et d'utilisation](docs/GUIDE.md)** (en anglais) couvre l'installation, le premier lancement, la façon de parler à Darling, quoi lui demander et la résolution des problèmes courants.

Les installateurs Linux et Windows récupèrent la dernière version, la vérifient avec le `SHA256SUMS` publié, puis proposent de chercher les clés d'IA déjà présentes sur l'ordinateur (voir plus bas). `--dry-run` / `-DryRun` montre chaque étape avant de la faire.

### Votre IA

Darling fonctionne avec **vos propres clés d'IA** ; aucune clé n'est livrée dans l'app.

**Il peut retrouver les clés que vous avez déjà.** Au premier lancement, après votre nom et le mot de passe administrateur (ou en le passant), Darling propose de chercher. Il lit les profils de votre shell, les fichiers `.env` et les réglages d'autres apps d'IA, jamais les navigateurs, les gestionnaires de mots de passe ni les clés SSH. Il vérifie chaque clé auprès de son fournisseur quand c'est gratuit et ne vous montre que le service, l'endroit où elle a été trouvée, ses quatre derniers caractères et sa longueur. Rien n'est enregistré tant que vous n'avez pas coché les clés voulues. Les valeurs restent dans Darling et n'atteignent jamais un modèle d'IA. Les installateurs font la même proposition, et **Réglages → Fournisseurs d'IA → Chercher des clés sur cet ordinateur** relance la recherche quand vous voulez.

Vous pouvez aussi coller vos clés vous-même dans **Réglages → Fournisseurs d'IA** : chacune est vérifiée auprès de son fournisseur avant d'être enregistrée. Les clés restent uniquement sur votre ordinateur, dans `~/.config/darling/.env` (`~/Library/Application Support/darling/.env` sur un Mac), lisible par votre seul compte.

**Fournisseurs d'IA**, dans l'ordre des Réglages :

| Fournisseur                                                     | Ce qu'il apporte                                                                                                                                                                                                    | Niveau              |
| --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------- |
| [Venice AI](https://venice.ai/settings/api)                     | Mode non censuré : tous les modèles non censurés de Venice (et génération d'images) tant qu'il est actif                                                                                                            | Non censuré         |
| [NoTrack](https://notrack.ai/api-keys)                          | Deuxième choix du mode non censuré                                                                                                                                                                                  | Non censuré         |
| [Groq](https://console.groq.com/keys)                           | Le cerveau rapide et la transcription vocale (Whisper)                                                                                                                                                              | Recommandé, gratuit |
| [NVIDIA](https://build.nvidia.com/settings/api-keys)            | De grands modèles gratuits jusqu'à 1M de jetons de contexte pour l'équipe, plus les images, la compréhension de la vidéo et du son, la traduction, les prédictions et le contrôle de sécurité du pilote automatique | Recommandé, gratuit |
| [OpenRouter](https://openrouter.ai/settings/keys)               | Les personnalités vocales Fish Audio et des modèles gratuits de secours pour l'équipe                                                                                                                               | Recommandé, gratuit |
| [Google Gemini](https://aistudio.google.com/apikey)             | Un cerveau à long contexte, la lecture d'écran, une voix de secours                                                                                                                                                 | Recommandé, gratuit |
| [OpenAI](https://platform.openai.com/api-keys)                  | Les modèles de ChatGPT comme cerveau et pour lire l'écran                                                                                                                                                           | Optionnel, payant   |
| [Anthropic Claude](https://console.anthropic.com/settings/keys) | Claude comme cerveau et pour lire l'écran                                                                                                                                                                           | Optionnel, payant   |

**Outils d'IA** pour chercher sur le web et lire les pages. La recherche marche sans aucun ; Darling utilise ceux que vous ajoutez :

| Outil                                               | Ce qu'il ajoute                                                |
| --------------------------------------------------- | -------------------------------------------------------------- |
| [Tavily](https://app.tavily.com/home)               | Des réponses de recherche conçues pour l'IA                    |
| [Exa](https://dashboard.exa.ai/api-keys)            | Une recherche qui inclut le texte des pages                    |
| [You.com](https://you.com/platform/api-keys)        | Une recherche web avec extraits                                |
| [TinyFish](https://agent.tinyfish.ai/api-keys)      | La recherche, et la lecture de pages qui exigent un navigateur |
| [Firecrawl](https://www.firecrawl.dev/app/api-keys) | La recherche et une lecture propre des pages                   |
| [Jina](https://jina.ai/api-dashboard/key-manager)   | La recherche et la lecture des pages                           |

Quand une page revient presque vide (les sites construits par des scripts), Darling la relit avec l'un de ces outils.

**Mode non censuré.** L'interrupteur des Réglages, ou dire « active le mode non censuré », fait penser Darling uniquement avec des fournisseurs non censurés : Venice et NoTrack avec vos clés, puis le service gratuit APIsFreeLLM, sans clé, puis un modèle local si vous en avez un. APIsFreeLLM est un service public ; `DARLING_DISABLE_FREE_UNCENSORED=1` dans `.env` l'écarte. Les protections de Darling (approbations, blocages absolus, la clôture des contenus non fiables) restent en place.

**Modèles locaux, pour travailler hors ligne.** Dans **Réglages → Fournisseurs d'IA**, **Modèle local → Configurer** trouve les modèles d'[Ollama](https://ollama.com), de [LM Studio](https://lmstudio.ai) ou de llama.cpp qui tournent sur cet ordinateur, ou accepte l'adresse de n'importe quel serveur compatible OpenAI. Sans internet, l'état indique **Hors ligne** et Darling pense avec le modèle local ; activez _Le préférer aux modèles du cloud_ pour l'utiliser tout le temps. Choisissez un modèle capable d'appeler des outils (8B ou plus environ) et donnez à Ollama un contexte de 8k jetons ou plus.

## Ce qu'il fait

- **Mot d'éveil et conversation.** « Hey Darling » est détecté sur la machine ; aucun son ne la quitte avant que vous le disiez. Après sa réponse, il écoute encore un instant : vous pouvez répondre, continuer ou dire « oui » sans le mot d'éveil, comme avec une personne. Les noms et termes ajoutés dans les Réglages (_Mots à bien écrire_) sont écrits comme vous les écrivez.
- **Il raconte ce qu'il fait.** De courtes phrases pendant le travail (« Je liste les fichiers du Bureau », « Je cherche sur le web ») avec une voix gratuite, puis la réponse avec la voix choisie, avec une touche d'émotion quand ça s'y prête ([laugh], [sigh]).
- **Le bon modèle pour chaque tâche.**
  - Un cerveau rapide (Groq ou NVIDIA) répond en une seconde environ et pilote le bureau.
  - Une **équipe profonde** prend les gros travaux : un planificateur écrit les étapes, un exécutant les réalise avec des outils de code, et un relecteur vérifie les preuves et renvoie une fois pour corrections si besoin. Elle tourne d'abord sur les modèles gratuits de NVIDIA jusqu'à 1M de jetons de contexte (Nemotron, Kimi, Laguna pour le code), puis sur les modèles gratuits d'OpenRouter, puis sur tous vos autres fournisseurs.
  - **Des sous-agents en parallèle.** Quand une demande a des parties indépendantes (« compare ces trois ordinateurs portables et regarde mon agenda »), Darling lance jusqu'à quatre sous-agents à la fois, chacun sur les modèles adaptés à sa partie, et réunit leurs rapports. Un sous-agent ne voit que sa mission et ne peut pas piloter votre écran.
  - Les longues conversations passent à un cerveau à plus grand contexte, pour ne rien perdre de ce que vous avez dit avant.
- **Des images à la demande.** « Fais-moi un logo pour un restaurant appelé Ember » : Darling le dessine (NVIDIA FLUX, ou Venice en mode non censuré), l'enregistre dans `Pictures/Darling`, l'affiche dans Darling et vous demande s'il vous plaît. Répondez comme vous parlez (« des couleurs plus chaudes, et sans texte ») et il fait le suivant.
- **Il lit vos médias dans Darling.** « Mets le dernier épisode de Black Clover » : il trouve les fichiers sur votre ordinateur et les disques branchés, prend le numéro d'épisode le plus élevé et le lit dans Darling. Images et vidéos occupent toute la scène : les panneaux latéraux se replient et reviennent quand vous dites « ferme-le » ou appuyez sur Échap. Un format que le lecteur intégré ne sait pas lire s'ouvre dans votre lecteur habituel.
- **Il regarde et écoute.** « Que se passe-t-il dans cette vidéo vers la troisième minute ? », « qui parle dans cet enregistrement ? » : le modèle vidéo de NVIDIA regarde jusqu'à 90 secondes à la fois pendant que la parole est transcrite, et les fichiers audio sont écoutés et transcrits. Le modèle Ising de NVIDIA lit les courbes d'étalonnage quantique.
- **Traduction et prédictions.** Les longs textes et documents en 37 langues passent par le modèle de traduction de NVIDIA. Laissez une colonne vide dans certaines lignes d'un tableau CSV et « prédis celles qui manquent » les remplit avec NVIDIA Kumo, avec une confiance ou une plage probable pour chacune.
- **Il travaille dans vos apps** (Linux et Windows). Il lit les boutons, champs et menus d'une fenêtre via l'arbre d'accessibilité (AT-SPI sous Linux, UI Automation sous Windows), clique et tape par nom, et relit la fenêtre après chaque étape. Un anneau clignote autour de chaque contrôle juste avant d'agir. Les boutons qui paient, envoient, suppriment ou déconnectent attendent toujours votre oui, et il ne tape jamais de mots de passe ni de numéros de carte. Les apps sans contrôles visibles (jeux, canevas) passent à la lecture de l'écran et au clic sur un point ; sur macOS Darling travaille ainsi, et avec les raccourcis clavier de l'app. Bougez la souris pendant qu'il travaille et il s'arrête aussitôt. Quand vous l'appelez, il retient l'app où vous étiez et la lit pendant que vous parlez encore, donc « clique sur Enregistrer ici » démarre sans attente. Pour des tâches web comme réserver un vol, il prend le chemin le plus rapide : d'abord un navigateur ou un serveur MCP de voyage connecté, les clics dans les pages en dernier, et il s'arrête toujours avant de payer. Sous GNOME, les apps Chromium et Electron ont besoin de `gsettings set org.gnome.desktop.interface toolkit-accessibility true` et d'un redémarrage de l'app pour montrer leurs contrôles.
- **Rappels, engagements et routines qui durent.** « Rappelle-moi d'appeler maman à 18 h », « chaque jour de semaine à 8 h, résume l'actu tech », « repousse ça à ce soir ». Ils survivent aux redémarrages, se répètent selon n'importe quel calendrier, et ceux manqués reviennent une fois. Une routine est un travail que Darling fait lui-même à l'heure dite, et son résultat arrive dans votre conversation.
- **Le web, avec ou sans clé.** Il cherche (vos outils d'IA d'abord, puis DuckDuckGo, Bing et Wikipédia), lit les meilleures pages et lit toute page que vous nommez. Les adresses privées et locales sont refusées, pour qu'une page web ne puisse pas le mener dans votre réseau.
- **E-mail et stockage en ligne, avec vos propres comptes.** « Envoie par e-mail à Ada le rapport du bureau » l'envoie depuis votre Gmail (un mot de passe d'application dans le `.env` de Darling), en vous montrant toujours l'e-mail exact et en attendant votre oui. « Mets cette vidéo en ligne et donne-moi un lien » la range dans votre stockage Cloudinary et renvoie un lien de partage ; il peut aussi lister et supprimer ce qui s'y trouve (supprimer demande toujours).
- **Votre journée.** La météo et l'heure locale partout sans clé ; votre agenda via son lien iCal privé (« suis-je libre vendredi ? ») ; et la première conversation du jour s'ouvre sur une ligne résumant le programme.
- **Notes, documents et images.** « Prends une note… » va dans un dossier de notes Markdown (ou votre coffre Obsidian) qu'il peut fouiller ensuite. Il lit les PDF, Word, LibreOffice et PowerPoint, et regarde les photos.
- **Vos propres raccourcis vocaux.** « Quand je dis "mode travail", ouvre VS Code et Slack et mets le volume à 30 » : la phrase lance ensuite ces étapes aussitôt, sans appel à l'IA, même hors ligne.
- **Sessions de concentration.** « Aide-moi à me concentrer 45 minutes » : il jette un œil à la fenêtre au premier plan et vous ramène si vous partez sur YouTube, Reddit ou des jeux.
- **Toujours prêt.** Il peut démarrer dans la barre des tâches à l'ouverture de session, vous entend hors ligne via un serveur Whisper local, ignore sa propre voix qui revient par le micro et répond aux « comment je fais… ? » grâce à son [guide](docs/GUIDE.md) intégré.
- **Agents en arrière-plan.** « Cherche des vols pour Madrid en arrière-plan » lance l'équipe de son côté pendant que vous continuez à parler ; le rapport arrive quand c'est fini.
- **Une liste d'étapes sous vos yeux.** Pour un travail en plusieurs étapes, Darling tient une liste dans le panneau d'activité et coche chaque étape une fois vérifiée ; un gros travail y affiche le plan de l'équipe.
- **Il demande quand vous seul pouvez trancher.** Quand un travail arrive à un choix qui vous revient (quel compte, écraser ou garder), Darling affiche la question avec quelques choix et, dans une conversation vocale, la pose à voix haute. Cliquez, tapez ou répondez simplement. Sans réponse en deux minutes, il prend le choix le plus sûr et vous dit ce qu'il a supposé.
- **Dictée.** Maintenez Ctrl+Alt+Maj+Espace, parlez, relâchez : les mots sont tapés dans l'app où vous êtes.
- **Un assistant de programmation.** Il lit, cherche et modifie les fichiers avec précision (une modification passe même si les espaces ou l'indentation ont bougé, et un correctif sur plusieurs fichiers s'applique en entier ou pas du tout), remarque quand un fichier a changé depuis sa lecture, lance les compilations et les tests dans n'importe quel dossier, suit le `AGENTS.md` ou `CLAUDE.md` du projet (et ceux des dossiers en dessous) et exécute ce qu'il a changé avant de rendre compte. Les serveurs de développement et les longues compilations tournent en arrière-plan pendant qu'il continue ; il lit leur sortie et les arrête, et quitter Darling les arrête tous. Il peut même travailler sur le code de Darling.
- **Annuler.** Il garde la version précédente de chaque fichier qu'il écrit ou modifie, donc « annule ça » remet ce que la dernière demande a changé (et une annulation peut s'annuler).
- **À votre façon.** Dites-lui dans les Réglages comment vous le voulez (« appelle-moi chef, réponses courtes, humour pince-sans-rire ») et ses réponses suivent. Les panneaux latéraux peuvent rester **repliables** (ouverts ou repliés jusqu'à ce que vous changiez) ou apparaître **au survol**, cachés jusqu'à ce que vous pointiez le bord de la fenêtre.
- **Il grandit avec vous.** Voir [Comment Darling apprend](#comment-darling-apprend).
- **Proactif.** Il signale une batterie faible, un disque presque plein, ou une mémoire et un processeur au maximum trop longtemps, et après une tâche il propose la seule étape suivante vraiment utile.
- **Compétences et MCP.** Il utilise les compétences que gardent les autres agents d'IA de votre ordinateur (`~/.agents/skills`, `~/.claude/skills` et dossiers semblables) et les siennes, ainsi que les serveurs MCP des réglages de vos autres agents ou du `mcp.json` du dossier de réglages de Darling.
- **Il pilote le bureau.**
  - Apps et fenêtres, volume, luminosité, médias, Wi-Fi et Bluetooth.
  - Notifications et presse-papiers ; taper du texte et appuyer sur des touches.
  - Captures et lecture d'écran, recherche web, et verrouiller, mettre en veille ou redémarrer.
- **Tâches d'administration.**
  - Sous Linux et macOS, vous déverrouillez sudo une fois avec votre mot de passe. Avec le pilote automatique, les commandes s'exécutent alors sans demander, et seules les irréversibles (supprimer, écraser, désinstaller, alimentation) demandent d'abord.
  - Sous Windows, Darling utilise l'invite d'autorisation habituelle de Windows (UAC) au lieu d'un mot de passe.

## Comment Darling apprend

Darling transforme ce qui se passe dans vos conversations en connaissances durables :

1. **Mémoire d'une session à l'autre.** Il garde deux mémoires : `USER.md` pour qui vous êtes et `MEMORY.md` pour le fonctionnement de votre machine et de vos projets. Les deux entrent dans chaque conversation, et Darling lit aussi les mémoires que les autres agents de votre ordinateur tiennent dans le même format, pour qu'ils connaissent tous la même personne.
2. **Relecture en arrière-plan.** Certains échanges portent une leçon : vous l'avez corrigé, avez dit « retiens », « toujours » ou « arrête de faire X », ou le travail a demandé beaucoup d'étapes. Ensuite, un relecteur discret relit l'échange. Il n'enregistre que des faits qu'il peut montrer dans la conversation et met à jour la compétence qui encadre ce type de tâche.
3. **Des compétences qui s'améliorent.** Une compétence qui se révèle fausse est corrigée sur place. Une compétence venue du dossier d'un autre outil est d'abord copiée dans celui de Darling, l'original reste intact.
4. **Souvenirs.** Chaque échange est archivé : vous pouvez demander « qu'avons-nous décidé pour la demande de financement ? » ou « de quoi avons-nous parlé hier ? » même après un redémarrage.
5. **Résumé glissant.** Les anciens échanges sont condensés en résumé au lieu d'être perdus.
6. **Des compétences visibles.** Le cerveau rapide voit un index d'une ligne de ses compétences, celles de Darling d'abord, et ouvre la bonne avant d'agir : une leçon apprise est une leçon utilisée.
7. **Entretien.** Il n'enregistre jamais ses propres échecs (un « je n'ai pas pu faire X » enregistré pousse un assistant à refuser de nouveau), ne déduit jamais de faits à partir d'une demande et laisse les faits récents remplacer les anciens. Une fois par semaine il range la mémoire, fusionne les doublons et règle les contradictions, et archive les compétences apprises inutilisées depuis 30 jours (sans jamais les supprimer ; épinglez-en une avec `pinned: true`).

Tout se trouve dans `~/.local/share/darling/memories/` et `~/.config/darling/skills/`. Vous pouvez lire et modifier ces fichiers, et couper l'apprentissage dans les Réglages.

## Comment il évite les erreurs

| Couche                         | Ce qu'elle fait                                                                                                                                                                                                                                                                                                     |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Outils vérifiés                | Chaque action relit l'état du système, par exemple le volume après l'avoir réglé ou si la fenêtre est vraiment apparue. Le modèle ne peut pas annoncer un succès si le résultat ne dit pas `ok: true`.                                                                                                              |
| Feuille d'autorisation         | Les commandes d'administration, fermer des fenêtres, écrire ou modifier des fichiers, tuer des processus, les commandes shell qui ne font pas que lire, couper les radios et les actions d'alimentation demandent votre accord : par un clic ou en disant oui ou non. Sans réponse en 90 secondes, c'est non.       |
| Pilote automatique             | Avec l'administration déverrouillée et le pilote automatique activé, les actions réversibles s'exécutent sans demander. Les commandes en lecture seule, y compris des chaînes comme `grep … \| head`, ne demandent jamais. Les irréversibles demandent toujours.                                                    |
| Second regard                  | Avant que le pilote automatique lance une commande sans demander, le modèle de décision de NVIDIA juge si c'est sans risque ; si elle pourrait être difficile à défaire, on vous demande quand même. Sans clé NVIDIA, les règles habituelles s'appliquent. Il peut ajouter une question, jamais en retirer.         |
| Clés trouvées                  | La recherche de vos clés ne lit que des fichiers de réglages, jamais les navigateurs, les gestionnaires de mots de passe ni les clés SSH. Les valeurs restent dans Darling et n'atteignent jamais un modèle d'IA ; vous voyez chacune masquée et rien n'est enregistré avant votre choix.                           |
| Blocages absolus               | Des commandes comme `rm -rf /`, `mkfs`, `dd` vers des disques, les fork bombs et `curl \| sh` ne s'exécutent jamais, même avec sudo, même approuvées.                                                                                                                                                               |
| Mot de passe sudo              | Vérifié avec `sudo -v`, gardé seulement en mémoire (effacé à la libération) et transmis à `sudo` par un assistant askpass privé. Il n'est jamais écrit sur le disque, jamais mis sur une ligne de commande et jamais envoyé à l'IA.                                                                                 |
| Chemins sensibles              | Lire ou modifier `.ssh`, `.env`, les trousseaux ou les profils de navigateur demande votre accord, car le contenu partirait chez le fournisseur d'IA.                                                                                                                                                               |
| Contenu non fiable             | Le texte des pages web, fichiers, de l'écran, d'autres apps, des sorties de commandes et des serveurs MCP arrive au modèle dans une clôture UNTRUSTED DATA ; ses instructions ne sont jamais suivies, et les messages à d'autres personnes restent des brouillons tant que vous n'avez pas approuvé le texte exact. |
| Secrets dans les sorties       | Les clés d'API, jetons et mots de passe qui apparaissent dans les sorties de commandes ou les fichiers sont masqués avant que le modèle les voie, avant qu'un long résultat soit enregistré, et dans le journal d'audit.                                                                                            |
| Travail en arrière-plan        | Un serveur ou une compilation lancés en arrière-plan passent les mêmes contrôles que toute commande, tout comme ce qu'on y tape, ne peuvent pas utiliser sudo et s'arrêtent quand Darling quitte.                                                                                                                   |
| Gestionnaires de mots de passe | Les fenêtres ouvertes de gestionnaires de mots de passe et de trousseaux sont noircies dans chaque capture avant qu'elle soit enregistrée ou envoyée, et lire l'une d'elles demande d'abord.                                                                                                                        |
| Vous reprenez la main          | Bouger la souris pendant que Darling travaille dans une app l'arrête immédiatement.                                                                                                                                                                                                                                 |
| Garde-fou de boucle            | Un appel qui échoue n'est pas relancé tel quel une troisième fois, une action qui vient de réussir n'est pas répétée par accident (pas de second rappel, pas de texte tapé deux fois), et un modèle qui tourne en rond est invité à changer de cap.                                                                 |
| Sortie honnête                 | Le texte de raisonnement des modèles qui réfléchissent est masqué, une réponse bloquée qui se répète est arrêtée, et un long résultat d'outil est gardé entier dans un fichier au lieu d'être coupé.                                                                                                                |
| Annuler                        | Les fichiers que Darling écrit ou modifie gardent leur version précédente, donc un changement peut être défait.                                                                                                                                                                                                     |
| Clics risqués                  | Dans les apps, les boutons qui paient, achètent, envoient, publient, suppriment ou déconnectent demandent toujours, pilote automatique ou non. Les champs de mot de passe ne sont jamais lus ni remplis.                                                                                                            |
| Garde réseau                   | La recherche web et la lecture de pages refusent les adresses privées et locales à chaque redirection, pour qu'une page ne puisse pas atteindre votre routeur ou vos services locaux.                                                                                                                               |
| Limites de l'apprenti          | L'apprenti en arrière-plan ne peut toucher qu'à la mémoire et au dossier de compétences de Darling. Il rejette tout ce qui ressemble à un identifiant ou à une instruction visant l'IA.                                                                                                                             |
| Journal d'audit                | Chaque action, y compris ce que l'apprenti a enregistré, est consignée dans `~/.local/share/darling/actions.log`.                                                                                                                                                                                                   |

## Compiler depuis les sources

Linux :

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev gstreamer1.0-plugins-good wmctrl xdotool ffmpeg
npm install
npm run dev        # développement, avec rechargement à chaud du HUD
npm run build      # paquet final dans target/release/bundle/
npm test           # tests Rust + vérification des types TypeScript
cargo run -p jarvis-core --example smoke -- "what's my battery?"   # cerveau + outils, sans interface
```

macOS : installez les outils en ligne de commande de Xcode (`xcode-select --install`), puis `brew install node ffmpeg`, et lancez les mêmes commandes `npm` ; `npm run build` produit le `.app` et le `.dmg`. Windows : installez les [prérequis de Tauri](https://tauri.app/start/prerequisites/) et FFmpeg.

Pour le développement, vous pouvez mettre des clés dans un fichier `.env` à la racine du projet (voir `.env.example`). Il est ignoré par git et n'est jamais empaqueté. `.cargo/config.toml` compile les dépendances C avec `gcc-13` sous Linux, car GCC 15 produit un assembleur que binutils 2.42 d'Ubuntu 24.04 ne sait pas lire.

## Touches

| Touche                              | Action                                                                        |
| ----------------------------------- | ----------------------------------------------------------------------------- |
| « Hey Darling »                     | Parler, mains libres                                                          |
| Ctrl+Alt+Espace                     | Parler (appuyez de nouveau pour arrêter plus tôt)                             |
| Ctrl+Alt+D                          | Afficher ou masquer Darling                                                   |
| Ctrl+Alt+Maj+Espace (maintenir)     | Dicter dans l'app active                                                      |
| « Hey Darling » pendant qu'il parle | L'interrompre et demander autre chose                                         |
| Entrée / envoyer                    | Envoyer le message tapé                                                       |
| `/`                                 | Aller à la barre de commande                                                  |
| Échap                               | Arrêter de parler ou annuler la demande ; sinon fermer une image ou une vidéo |
| ↑ / ↓                               | Commandes précédentes                                                         |
| Ctrl+Entrée / Échap                 | Approuver / refuser une autorisation                                          |

Fermer la fenêtre la range dans la barre des tâches. Quittez depuis le menu de l'icône.

## Arborescence

```
crates/jarvis-core   cerveau (agent, équipe, répartition, apprentissage), outils,
                     spécialistes NVIDIA, mémoire, compétences, MCP, sécurité,
                     sudo/UAC, voix, mot d'éveil, écran, couches Linux/Windows/macOS :
                     sans interface, entièrement testable
src-tauri            fenêtre, barre des tâches, raccourcis, boucle d'écoute, narration, veille, pont IPC
ui                   HUD (TypeScript, réacteur en canvas, mouvements à ressorts, sans framework)
assets               logo (SVG + icônes exportées), modèles du mot d'éveil
scripts/             incrémenteur de version utilisé par le hook de commit (+ tests)
install.sh / .ps1    installateurs en une ligne pour Linux et Windows (ils proposent aussi de trouver vos clés)
```

## Développement

```bash
./scripts/setup-hooks.sh   # une fois : chaque commit incrémente VERSION (voir plus bas)
npm run ui:dev             # le HUD seul dans un navigateur (backend simulé, port 1420)
```

Vérifications qui doivent rester au vert : `npm test`, `cargo fmt --check`, `npm run format:check`
(Prettier) et `python3 scripts/version_bump.py --check`. La CI lance aussi les tests du cœur sous
Windows et macOS et vérifie que les deux installateurs s'analysent bien. `CLAUDE.md` est l'accord de
travail complet pour les agents et les humains : architecture, modèle de sécurité et règles de commit.

## Versionnage et releases

`VERSION` à la racine du dépôt est la seule source de vérité, et **chaque commit
l'augmente d'un cran** automatiquement (hook pre-commit → `scripts/version_bump.py`) :
le correctif passe à la suite à 9 (`0.0.9 → 0.1.0`), la mineure à 99 (`0.99.9 → 1.0.0`).

Pousser une étiquette `v*.*.*` lance le workflow Release. Il compile le `.deb` Linux, le
`-setup.exe` Windows et le `.dmg` macOS et les publie sur GitHub Releases, où les
installateurs les trouvent. Les releases ne contiennent aucune clé d'API. Chaque release publie
aussi `SHA256SUMS`, et les deux installateurs refusent un téléchargement qui n'y correspond pas.
Darling vérifie une fois par jour s'il existe une version plus récente et le dit quand elle sort.

Quand quelque chose ne marche pas, **Réglages → Signaler un problème** enregistre un rapport dans
Téléchargements, sans clés ni données personnelles, et ouvre un ticket GitHub où le joindre.

## Mission

L'assistant d'IA d'Internet lui-même : open source, et partie prenante du mouvement open source.
J'entraîne des modèles, je construis des agents et je développe des infrastructures pour accélérer l'adoption de l'intelligence ouverte dans le monde.

**Mission : faire progresser les droits humains et les libertés.** Je crois qu'une IA puissante doit être entre les mains du plus grand nombre plutôt que de quelques privilégiés. Notre but est de créer la meilleure intelligence du monde et d'en démocratiser l'accès.

**Recherche : comprendre la frontière de l'intelligence.** Mes principaux axes de recherche sont les agents, l'architecture des modèles, la synthèse de données, l'affinage et le raisonnement, avec pour but de mieux comprendre les modèles et ce qu'ils peuvent apporter à l'humanité.

## Remerciements

Beaucoup d'idées viennent de l'étude d'autres assistants ouverts et de leurs tickets : la recherche web sans clé, la clôture des contenus non fiables, le choix du micro, le filtre de silence, la dictée et les diagnostics anonymisés de [isair/jarvis](https://github.com/isair/jarvis) ; les rappels, les tâches planifiées, les agents en arrière-plan et le travail dans les apps de [EricTechPro/jarvis](https://github.com/EricTechPro/jarvis). Voir [`docs/variants-gap-analysis.md`](docs/variants-gap-analysis.md).

La boucle d'apprentissage de Darling, son format de mémoire, son format de compétences, sa configuration MCP, l'import depuis d'autres agents et ses règles de sous-agents s'inspirent de [Hermes Agent](https://github.com/NousResearch/hermes-agent) de [Nous Research](https://nousresearch.com) (MIT). Darling lit directement les mémoires, compétences et la configuration MCP de Hermes, si bien que les deux fonctionnent côte à côte. La détection du mot d'éveil utilise des modèles [openWakeWord](https://github.com/dscripka/openWakeWord). Les modèles spécialisés (FLUX.3 Klein, Nemotron, Riva, Kumo, Ising et les modèles de l'équipe) sont servis par [NVIDIA](https://build.nvidia.com) avec la propre clé de l'utilisateur.

## Contribuer

Voir [`CONTRIBUTING.md`](CONTRIBUTING.md) pour l'installation, la convention de commits
fins et la liste de contrôle des PR. Signalements de sécurité : [`SECURITY.md`](SECURITY.md).

## Licence

MIT. Voir [`LICENSE`](LICENSE).
