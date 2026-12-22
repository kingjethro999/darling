<p align="center"><img src="assets/logo.svg" width="120" alt="Darling-Logo" /></p>

# Darling

**Ein Desktop-Assistent, der sich selbst weiterentwickelt, gebaut von [King Jethro](https://github.com/kingjethro999).** Er macht aus dem, was er lernt, Fähigkeiten, korrigiert diese Fähigkeiten, wenn sie sich als falsch erweisen, und behält von Sitzung zu Sitzung ein Bild davon, wer du bist. Sag **„Hey Darling“** von überall aus: Er handelt mit geprüften Werkzeugen auf deinem Computer, antwortet laut und gibt große Aufgaben an ein Team von KI-Modellen weiter, das die Arbeit plant, erledigt und prüft.

[![CI](https://github.com/kingjethro999/darling/actions/workflows/ci.yml/badge.svg)](https://github.com/kingjethro999/darling/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kingjethro999/darling?label=version)](https://github.com/kingjethro999/darling/releases)

**Lies das auf:** [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (BR)](README.pt.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh.md) · [Русский](README.ru.md)

![Darling-HUD](assets/readme-hud.png)

## Installation

**Linux** (Ubuntu/Debian, GNOME unter X11):

```bash
curl -fsSL https://raw.githubusercontent.com/kingjethro999/darling/main/install.sh | bash
```

**Windows** 10/11 (PowerShell):

```powershell
irm https://raw.githubusercontent.com/kingjethro999/darling/main/install.ps1 | iex
```

**macOS** (Apple Silicon): Lade `Darling_<Version>_aarch64.dmg` von den [Releases](https://github.com/kingjethro999/darling/releases) herunter, zieh Darling in „Programme“ und öffne es beim ersten Mal per Rechtsklick → **Öffnen** (die App ist noch nicht signiert). Installiere FFmpeg für das Mikrofon mit `brew install ffmpeg`. macOS fragt dich, ob du Mikrofon, Bedienungshilfen (den Computer steuern), Automation (andere Apps steuern) und Bildschirmaufnahme (den Bildschirm lesen) erlauben willst, sobald Darling sie zum ersten Mal braucht.

Neu hier? Die **[Einrichtungs- und Bedienungsanleitung](docs/GUIDE.md)** (auf Englisch) erklärt Installation, ersten Start, das Sprechen mit Darling, was du fragen kannst und wie du häufige Probleme löst.

Die Installer für Linux und Windows holen das neueste Release, prüfen es gegen die veröffentlichten `SHA256SUMS` und bieten dann an, KI-Schlüssel zu suchen, die schon auf dem Computer liegen (siehe unten). `--dry-run` / `-DryRun` zeigt jeden Schritt vorher.

### Deine KI

Darling läuft mit **deinen eigenen KI-Schlüsseln**; in der App steckt kein Schlüssel.

**Er findet die Schlüssel, die du schon hast.** Beim ersten Start, nach deinem Namen und dem Admin-Passwort (oder wenn du es überspringst), bietet Darling an zu suchen. Er liest deine Shell-Profile, `.env`-Dateien und die Einstellungen anderer KI-Apps, niemals Browser, Passwortmanager oder SSH-Schlüssel. Jeden Schlüssel prüft er beim Anbieter, wo das kostenlos geht, und zeigt dir nur den Dienst, den Fundort, die letzten vier Zeichen und die Länge. Gespeichert wird nichts, bis du die gewünschten Schlüssel ankreuzt. Die Werte bleiben in Darling und erreichen nie ein KI-Modell. Die Installer machen dasselbe Angebot, und **Einstellungen → KI-Anbieter → Schlüssel auf diesem Computer suchen** sucht jederzeit erneut.

Du kannst Schlüssel auch selbst in **Einstellungen → KI-Anbieter** einfügen: Jeder wird vor dem Speichern beim Anbieter geprüft. Schlüssel liegen nur auf deinem Computer, in `~/.config/darling/.env` (`~/Library/Application Support/darling/.env` auf dem Mac), nur für dein Benutzerkonto lesbar.

**KI-Anbieter**, so wie die Einstellungen sie auflisten:

| Anbieter                                                        | Wofür                                                                                                                                                                          | Stufe                     |
| --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------- |
| [Venice AI](https://venice.ai/settings/api)                     | Unzensierter Modus: Solange er an ist, denkt Darling nur mit Venice (und NoTrack)                                                                                              | Unzensiert                |
| [NoTrack](https://notrack.ai/api-keys)                          | Zweite Wahl des unzensierten Modus                                                                                                                                             | Unzensiert                |
| [Groq](https://console.groq.com/keys)                           | Das schnelle Sprachhirn und die Spracherkennung                                                                                                                                | Empfohlen, kostenlos      |
| [NVIDIA](https://build.nvidia.com/settings/api-keys)            | Große kostenlose Modelle mit bis zu 1M Token Kontext für das Team, dazu Bilder, Video- und Tonverständnis, Übersetzung, Vorhersagen und die Sicherheitsprüfung des Autopiloten | Empfohlen, kostenlos      |
| [OpenRouter](https://openrouter.ai/settings/keys)               | Weitere kostenlose Teammodelle und die Fish-Audio-Stimme                                                                                                                       | Empfohlen, kostenlos      |
| [Google Gemini](https://aistudio.google.com/apikey)             | Ein Hirn mit langem Kontext, Bildschirmlesen, eine Ersatzstimme                                                                                                                | Empfohlen, kostenlos      |
| [OpenAI](https://platform.openai.com/api-keys)                  | Die Modelle von ChatGPT als Hirn und zum Bildschirmlesen                                                                                                                       | Optional, kostenpflichtig |
| [Anthropic Claude](https://console.anthropic.com/settings/keys) | Claude als Hirn und zum Bildschirmlesen                                                                                                                                        | Optional, kostenpflichtig |

**KI-Werkzeuge** für die Websuche und das Lesen von Seiten. Die Suche funktioniert auch ohne; Darling nutzt die, die du hinzufügst:

| Werkzeug                                            | Was es bringt                                               |
| --------------------------------------------------- | ----------------------------------------------------------- |
| [Tavily](https://app.tavily.com/home)               | Suchantworten, gemacht für KI                               |
| [Exa](https://dashboard.exa.ai/api-keys)            | Suche mit dem Seitentext dabei                              |
| [You.com](https://you.com/platform/api-keys)        | Websuche mit Ausschnitten                                   |
| [TinyFish](https://agent.tinyfish.ai/api-keys)      | Suche, und das Lesen von Seiten, die einen Browser brauchen |
| [Firecrawl](https://www.firecrawl.dev/app/api-keys) | Suche und sauberes Lesen von Seiten                         |
| [Jina](https://jina.ai/api-dashboard/key-manager)   | Suche und Lesen von Seiten                                  |

Kommt eine Seite fast leer zurück (Seiten, die sich per Skript aufbauen), liest Darling sie mit einem dieser Werkzeuge noch einmal.

**Unzensierter Modus.** Der Schalter in den Einstellungen, oder „schalte den unzensierten Modus ein“, lässt Darling nur mit unzensierten Anbietern denken: Venice und NoTrack mit deinen Schlüsseln, dann dem kostenlosen APIsFreeLLM-Dienst ohne Schlüssel, dann einem lokalen Modell, falls vorhanden. APIsFreeLLM ist ein öffentlicher Dienst; `DARLING_DISABLE_FREE_UNCENSORED=1` in der `.env` lässt ihn weg. Darlings eigene Schutzmechanismen (Freigaben, harte Sperren, der Zaun um nicht vertrauenswürdige Inhalte) gelten weiter.

**Lokale Modelle für die Offline-Nutzung.** In **Einstellungen → KI-Anbieter** findet **Lokales Modell → Einrichten** Modelle von [Ollama](https://ollama.com), [LM Studio](https://lmstudio.ai) oder llama.cpp auf diesem Computer, oder nimmt die Adresse eines beliebigen OpenAI-kompatiblen Servers. Ohne Internet zeigt der Status **Offline**, und Darling denkt mit dem lokalen Modell; schalte _Lieber als Cloud-Modelle nutzen_ ein, um es immer zu verwenden. Nimm ein Modell, das Werkzeuge aufrufen kann (etwa 8B oder größer), und gib Ollama einen Kontext von 8k Token oder mehr.

## Was es tut

- **Weckwort und Gespräch.** „Hey Darling“ wird auf dem Gerät erkannt; kein Ton verlässt den Rechner, bevor du es sagst. Nach der Antwort hört er noch kurz zu, sodass du antworten, weitermachen oder „ja“ sagen kannst, ohne das Weckwort, wie mit einem Menschen. Namen und Begriffe, die du in den Einstellungen einträgst (_Wörter richtig schreiben_), werden so geschrieben, wie du sie schreibst.
- **Er erzählt, was er tut.** Kurze Sätze während der Arbeit („Liste die Dateien auf dem Desktop“, „Suche im Web“) mit einer kostenlosen Stimme, dann die Antwort mit deiner gewählten Stimme, mit etwas Gefühl, wenn es passt ([laugh], [sigh]).
- **Das richtige Modell für jede Aufgabe.**
  - Ein schnelles Hirn (Groq oder NVIDIA) antwortet in etwa einer Sekunde und steuert den Desktop.
  - Ein **tiefes Team** übernimmt die großen Aufgaben: Ein Planer schreibt die Schritte, ein Ausführer setzt sie mit Programmierwerkzeugen um, und ein Prüfer kontrolliert die Belege und schickt die Arbeit bei Bedarf einmal zur Korrektur zurück. Es läuft zuerst auf NVIDIAs kostenlosen Modellen mit bis zu 1M Token Kontext (Nemotron, Kimi, Laguna für Code), dann auf den kostenlosen Modellen von OpenRouter, dann auf jedem anderen Anbieter, den du hast.
  - **Unteragenten parallel.** Hat eine Anfrage unabhängige Teile („vergleich diese drei Laptops und schau in meinen Kalender“), schickt Darling bis zu vier Unteragenten gleichzeitig los, jeden auf den Modellen, die zu seinem Teil passen, und führt ihre Berichte zusammen. Ein Unteragent sieht nur seinen Auftrag und kann deinen Bildschirm nicht steuern.
  - Lange Gespräche wechseln zu einem Hirn mit größerem Kontext, damit nichts von dem verloren geht, was du vorher gesagt hast.
- **Bilder auf Wunsch.** „Mach mir ein Logo für ein Restaurant namens Ember“: Darling zeichnet es (NVIDIA FLUX oder Venice im unzensierten Modus), speichert es in `Pictures/Darling`, zeigt es in Darling und fragt, ob es dir gefällt. Antworte, wie du sprichst („wärmere Farben und ohne Text“), und er macht das nächste.
- **Spielt deine Medien in Darling ab.** „Spiel die neueste Folge von Black Clover“: Er findet die Dateien auf deinem Computer und angeschlossenen Laufwerken, nimmt die höchste Folgennummer und spielt sie in Darling ab. Bilder und Videos bekommen die ganze Bühne: Die Seitenleisten klappen weg und kommen zurück, wenn du „schließ es“ sagst oder Esc drückst. Ein Format, das der eingebaute Player nicht abspielen kann, öffnet sich in deinem gewohnten Player.
- **Sieht und hört zu.** „Was passiert in diesem Video um Minute drei?“, „wer spricht in dieser Aufnahme?“: NVIDIAs Videomodell schaut bis zu 90 Sekunden auf einmal, während die Sprache mitgeschrieben wird, und Tondateien werden angehört und transkribiert. Kalibrierdiagramme von Quantencomputern liest NVIDIAs Ising-Modell.
- **Übersetzung und Vorhersagen.** Lange Texte und Dokumente in 37 Sprachen laufen über NVIDIAs Übersetzungsmodell. Lass in einer CSV-Tabelle eine Spalte in einigen Zeilen leer, und „sag die fehlenden voraus“ füllt sie mit NVIDIA Kumo, mit einer Sicherheit oder einem wahrscheinlichen Bereich für jede.
- **Arbeitet in deinen Apps** (Linux und Windows). Er liest die Schaltflächen, Felder und Menüs eines Fensters über den Barrierefreiheitsbaum (AT-SPI unter Linux, UI Automation unter Windows), klickt und tippt nach Namen und prüft das Fenster nach jedem Schritt erneut. Ein Ring blinkt um jedes Element, kurz bevor er handelt. Schaltflächen, die bezahlen, senden, löschen oder abmelden, warten immer auf dein Ja, und er tippt nie Passwörter oder Kartennummern. Apps ohne sichtbare Elemente (Spiele, Zeichenflächen) lesen stattdessen den Bildschirm und klicken auf einen Punkt; auf macOS arbeitet Darling so, und mit den Tastenkürzeln der App. Bewegst du die Maus, während er arbeitet, hört er sofort auf. Rufst du ihn, merkt er sich die App, in der du warst, und liest sie, während du noch sprichst, sodass „klick hier auf Speichern“ ohne Wartezeit startet. Für Webaufgaben wie eine Flugbuchung nimmt er den schnellsten Weg: zuerst einen verbundenen Browser- oder Reise-MCP-Server, Klicken durch Seiten zuletzt, und er hält immer vor dem Bezahlen an. Chromium- und Electron-Apps unter GNOME brauchen `gsettings set org.gnome.desktop.interface toolkit-accessibility true` und einen Neustart der App, bevor sie ihre Elemente zeigen.
- **Erinnerungen, Zusagen und Routinen, die bleiben.** „Erinnere mich um 18 Uhr, Mama anzurufen“, „an jedem Werktag um 8 fass die Technews zusammen“, „verschieb das auf heute Abend“. Sie überstehen Neustarts, wiederholen sich nach jedem Plan, und verpasste kommen einmal zurück. Eine Routine ist eine Aufgabe, die Darling zu dieser Zeit selbst erledigt; das Ergebnis landet in deinem Gespräch.
- **Das Web, mit oder ohne Schlüssel.** Er sucht (zuerst mit deinen KI-Werkzeugen, dann DuckDuckGo, Bing und Wikipedia), liest die besten Seiten und jede Seite, die du nennst. Private und lokale Adressen werden abgelehnt, damit eine Webseite ihn nicht in dein Netz lenken kann.
- **E-Mail und Cloudspeicher mit deinen eigenen Konten.** „Schick Ada den Bericht vom Desktop per Mail“ sendet aus deinem Gmail (ein App-Passwort in Darlings `.env`), zeigt dir immer die genaue Mail und wartet auf dein Ja. „Lad dieses Video hoch und gib mir einen Link“ legt es in deinen Cloudinary-Speicher und gibt einen Freigabelink zurück; er kann dort auch auflisten und löschen (Löschen fragt immer).
- **Dein Tag.** Wetter und Ortszeit überall ohne Schlüssel; dein Kalender über seinen privaten iCal-Link („habe ich Freitag Zeit?“); und das erste Gespräch des Tages beginnt mit einer Zeile dazu, was ansteht.
- **Notizen, Dokumente und Bilder.** „Notier dir…“ landet in einem Markdown-Notizordner (oder deinem Obsidian-Tresor), den er später durchsuchen kann. Er liest PDF-, Word-, LibreOffice- und PowerPoint-Dateien und schaut sich Fotos an.
- **Deine eigenen Sprachkürzel.** „Wenn ich ‚Arbeitsmodus‘ sage, öffne VS Code und Slack und stell die Lautstärke auf 30“: Der Satz führt diese Schritte dann sofort aus, ohne KI-Aufruf, auch offline.
- **Fokuszeiten.** „Hilf mir, mich 45 Minuten zu konzentrieren“: Er wirft einen Blick auf das Fenster im Vordergrund und holt dich von YouTube, Reddit oder Spielen zurück.
- **Immer bereit.** Er kann beim Anmelden im Infobereich starten, hört dich offline über einen lokalen Whisper-Server, ignoriert die eigene Stimme, die über das Mikrofon zurückkommt, und beantwortet „wie mache ich…?“ aus seiner eingebauten [Anleitung](docs/GUIDE.md).
- **Hintergrundagenten.** „Recherchier im Hintergrund Flüge nach Madrid“ startet das Team allein, während du weiterredest; der Bericht kommt, wenn es fertig ist.
- **Eine Checkliste zum Mitverfolgen.** Bei einer Aufgabe mit mehreren Schritten führt Darling eine Checkliste im Aktivitätsbereich und hakt jeden Schritt ab, sobald er geprüft ist; bei großen Aufgaben erscheint so der Plan des Teams.
- **Er fragt, wenn nur du entscheiden kannst.** Kommt eine Aufgabe an eine Entscheidung, die nur du treffen kannst (welches Konto, überschreiben oder behalten), zeigt Darling die Frage mit ein paar Antworten an und stellt sie im Sprachgespräch laut. Klick, tipp oder antworte einfach. Ohne Antwort nach zwei Minuten nimmt er die sicherste Wahl und sagt dir, wovon er ausgegangen ist.
- **Diktat.** Halte Strg+Alt+Umschalt+Leertaste, sprich, lass los: Die Wörter werden in die App getippt, in der du gerade bist.
- **Ein Programmierassistent.** Er liest, durchsucht und bearbeitet Dateien exakt (eine Änderung greift auch, wenn Leerzeichen oder Einrückung abweichen, und ein Patch über mehrere Dateien wird ganz oder gar nicht angewendet), merkt, wenn sich eine Datei seit dem Lesen geändert hat, startet Builds und Tests in jedem Ordner, folgt der `AGENTS.md` oder `CLAUDE.md` des Projekts (und denen in Unterordnern) und führt aus, was er geändert hat, bevor er berichtet. Entwicklungsserver und lange Builds laufen im Hintergrund, während er weiterarbeitet; er liest ihre Ausgabe und stoppt sie, und beim Beenden von Darling werden alle gestoppt. Er kann sogar an Darlings eigenem Code arbeiten.
- **Rückgängig.** Er behält die vorige Version jeder Datei, die er schreibt oder bearbeitet, sodass „mach das rückgängig“ zurückholt, was die letzte Anfrage geändert hat (und auch das Rückgängigmachen lässt sich rückgängig machen).
- **Auf deine Art.** Sag ihm in den Einstellungen, wie er sein soll („nenn mich Chef, kurze Antworten, trockener Humor“), und seine Antworten folgen dem. Die Seitenleisten können **einklappbar** bleiben (offen oder eingeklappt, bis du es änderst) oder **beim Darüberfahren** erscheinen, unsichtbar, bis du auf den Fensterrand zeigst.
- **Wächst mit dir.** Siehe [Wie Darling lernt](#wie-darling-lernt).
- **Vorausschauend.** Er meldet einen schwachen Akku, eine fast volle Festplatte oder Speicher und CPU, die lange am Anschlag sind, und bietet nach einer Aufgabe den einen nächsten Schritt an, der wirklich hilft.
- **Fähigkeiten und MCP.** Er nutzt die Fähigkeiten, die andere KI-Agenten auf deinem Computer ablegen (`~/.agents/skills`, `~/.claude/skills` und ähnliche Ordner), und seine eigenen, dazu MCP-Server aus den Einstellungen deiner anderen Agenten oder aus `mcp.json` in Darlings Einstellungsordner.
- **Steuert den Desktop.**
  - Apps und Fenster, Lautstärke, Helligkeit, Medien, WLAN und Bluetooth.
  - Benachrichtigungen und die Zwischenablage; Text tippen und Tasten drücken.
  - Bildschirmfotos und Bildschirmlesen, Websuche sowie Sperren, Ruhezustand oder Neustart.
- **Admin-Aufgaben.**
  - Unter Linux und macOS entsperrst du sudo einmal mit deinem Passwort. Mit eingeschaltetem Autopiloten laufen Befehle dann ohne Rückfrage, und nur unumkehrbare (löschen, überschreiben, deinstallieren, Energie) fragen vorher.
  - Unter Windows nutzt Darling die normale Windows-Berechtigungsabfrage (UAC) statt eines Passworts.

## Wie Darling lernt

Darling macht aus dem, was in deinen Gesprächen passiert, dauerhaftes Wissen:

1. **Gedächtnis über Sitzungen hinweg.** Er führt zwei Speicher: `USER.md` dafür, wer du bist, und `MEMORY.md` dafür, wie dein Rechner und deine Projekte funktionieren. Beide fließen in jedes Gespräch ein, und Darling liest auch die Erinnerungen, die andere Agenten auf deinem Computer im selben Format führen, damit alle denselben Menschen kennen.
2. **Prüfung im Hintergrund.** Manche Gesprächsrunden enthalten eine Lektion: Du hast ihn korrigiert, „merk dir“, „immer“ oder „hör auf mit X“ gesagt, oder die Arbeit brauchte viele Schritte. Danach liest ein stiller Prüfer den Austausch noch einmal. Er speichert nur Fakten, auf die er im Gespräch zeigen kann, und aktualisiert die Fähigkeit, die diese Art Aufgabe regelt.
3. **Fähigkeiten, die besser werden.** Eine Fähigkeit, die sich als falsch erweist, wird an Ort und Stelle korrigiert. Eine Fähigkeit aus dem Ordner eines anderen Werkzeugs wird zuerst in Darlings eigenen kopiert, das Original bleibt unberührt.
4. **Erinnern.** Jeder Austausch wird archiviert, sodass du auch nach Neustarts fragen kannst: „Was haben wir zum Förderantrag beschlossen?“ oder „worüber haben wir gestern gesprochen?“.
5. **Laufende Zusammenfassung.** Ältere Runden werden zu einer Zusammenfassung verdichtet, statt verloren zu gehen.
6. **Sichtbare Fähigkeiten.** Das schnelle Hirn sieht einen einzeiligen Index seiner Fähigkeiten, Darlings eigene zuerst, und öffnet die passende, bevor es handelt: Eine gelernte Lektion ist eine genutzte Lektion.
7. **Pflege.** Er speichert nie die eigenen Fehlschläge (ein gespeichertes „konnte X nicht“ bringt einen Assistenten dazu, wieder abzulehnen), leitet nie Fakten aus einer Anfrage ab und lässt neue Fakten alte ersetzen. Einmal pro Woche räumt er das Gedächtnis auf, führt Doppeltes zusammen und klärt Widersprüche, und archiviert gelernte Fähigkeiten, die 30 Tage ungenutzt waren (er löscht sie nie; heft eine mit `pinned: true` an).

Alles liegt in `~/.local/share/darling/memories/` und `~/.config/darling/skills/`. Du kannst diese Dateien lesen und bearbeiten und das Lernen in den Einstellungen abschalten.

## Wie es Fehler vermeidet

| Schicht                         | Was sie tut                                                                                                                                                                                                                                                                                    |
| ------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Geprüfte Werkzeuge              | Jede Aktion liest den Systemzustand zurück, etwa die Lautstärke nach dem Einstellen oder ob das Fenster wirklich erschienen ist. Das Modell darf keinen Erfolg melden, wenn das Ergebnis nicht `ok: true` sagt.                                                                                |
| Freigabeblatt                   | Admin-Befehle, Fenster schließen, Dateien schreiben oder bearbeiten, Prozesse beenden, Shell-Befehle, die nicht nur lesen, Funk abschalten und Energieaktionen brauchen eine Freigabe: per Klick oder per Ja oder Nein. Keine Antwort in 90 Sekunden heißt Nein.                               |
| Autopilot                       | Mit entsperrtem Admin und eingeschaltetem Autopiloten laufen umkehrbare Aktionen ohne Rückfrage. Nur lesende Befehle, auch Ketten wie `grep … \| head`, fragen nie. Unumkehrbare fragen immer.                                                                                                 |
| Zweiter Blick                   | Bevor der Autopilot einen Befehl ohne Rückfrage ausführt, beurteilt NVIDIAs Entscheidungsmodell, ob das gefahrlos ist; könnte er schwer rückgängig zu machen sein, wirst du doch gefragt. Ohne NVIDIA-Schlüssel gelten die üblichen Regeln. Er kann eine Frage hinzufügen, nie eine wegnehmen. |
| Gefundene Schlüssel             | Die Schlüsselsuche liest nur Einstellungsdateien, niemals Browser, Passwortmanager oder SSH-Schlüssel. Die Werte bleiben in Darling und erreichen nie ein KI-Modell; du siehst jeden maskiert, und gespeichert wird erst, was du auswählst.                                                    |
| Harte Sperren                   | Befehle wie `rm -rf /`, `mkfs`, `dd` auf Laufwerke, Fork-Bomben und `curl \| sh` werden nie ausgeführt, auch nicht mit sudo oder Freigabe.                                                                                                                                                     |
| sudo-Passwort                   | Wird mit `sudo -v` geprüft, nur im Speicher gehalten (beim Freigeben genullt) und über einen privaten askpass-Helfer an `sudo` übergeben. Es wird nie auf die Platte geschrieben, nie auf eine Befehlszeile gelegt und nie an die KI geschickt.                                                |
| Sensible Pfade                  | Lesen oder Bearbeiten von `.ssh`, `.env`, Schlüsselbunden oder Browserprofilen braucht eine Freigabe, weil der Inhalt an den KI-Anbieter ginge.                                                                                                                                                |
| Nicht vertrauenswürdige Inhalte | Text aus Webseiten, Dateien, dem Bildschirm, anderen Apps, Befehlsausgaben und MCP-Servern erreicht das Modell in einem UNTRUSTED-DATA-Zaun; Anweisungen darin werden nie befolgt, und Nachrichten an andere bleiben Entwürfe, bis du den genauen Text freigibst.                              |
| Geheimnisse in Ausgaben         | API-Schlüssel, Tokens und Passwörter in Befehlsausgaben oder Dateien werden maskiert, bevor das Modell sie sieht, bevor ein langes Ergebnis gespeichert wird, und im Prüfprotokoll.                                                                                                            |
| Arbeit im Hintergrund           | Ein Server oder Build im Hintergrund durchläuft dieselben Prüfungen wie jeder Befehl, kann kein sudo nutzen und wird beim Beenden von Darling gestoppt.                                                                                                                                        |
| Passwortmanager                 | Offene Fenster von Passwortmanagern und Schlüsselbunden werden in jedem Bildschirmfoto geschwärzt, bevor es gespeichert oder gesendet wird, und das Lesen eines solchen Fensters fragt vorher.                                                                                                 |
| Du übernimmst                   | Bewegst du die Maus, während Darling in einer App arbeitet, hört er sofort auf.                                                                                                                                                                                                                |
| Schleifenschutz                 | Ein fehlschlagender Aufruf wird nicht unverändert ein drittes Mal wiederholt, eine gerade gelungene Aktion nicht aus Versehen wiederholt (keine zweite Erinnerung, kein doppelt getippter Text), und ein Modell, das sich im Kreis dreht, soll den Kurs ändern.                                |
| Ehrliche Ausgabe                | Denktext von Reasoning-Modellen wird verborgen, eine Antwort, die sich festfährt und wiederholt, wird gestoppt, und ein langes Werkzeugergebnis wird vollständig in einer Datei behalten, statt abgeschnitten zu werden.                                                                       |
| Rückgängig                      | Dateien, die Darling schreibt oder bearbeitet, behalten ihre vorige Version, sodass eine Änderung zurückgenommen werden kann.                                                                                                                                                                  |
| Riskante Klicks                 | In Apps fragen Schaltflächen, die bezahlen, kaufen, senden, posten, löschen oder abmelden, immer nach, mit oder ohne Autopilot. Passwortfelder werden nie gelesen oder befüllt.                                                                                                                |
| Netzwerkschutz                  | Websuche und Seitenlesen lehnen private und lokale Adressen bei jeder Weiterleitung ab, damit eine Seite deinen Router oder lokale Dienste nicht erreicht.                                                                                                                                     |
| Grenzen des Lerners             | Der Lerner im Hintergrund darf nur das Gedächtnis und Darlings eigenen Fähigkeitenordner anfassen. Er lehnt alles ab, was wie ein Zugangsdatum oder eine an die KI gerichtete Anweisung aussieht.                                                                                              |
| Prüfprotokoll                   | Jede Aktion, auch was der Lerner gespeichert hat, wird in `~/.local/share/darling/actions.log` festgehalten.                                                                                                                                                                                   |

## Aus dem Quellcode bauen

Linux:

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev gstreamer1.0-plugins-good wmctrl xdotool ffmpeg
npm install
npm run dev        # Entwicklung, mit Hot Reload für das HUD
npm run build      # Release-Paket in target/release/bundle/
npm test           # Rust-Tests + TypeScript-Typprüfung
cargo run -p jarvis-core --example smoke -- "what's my battery?"   # Hirn + Werkzeuge, ohne Oberfläche
```

macOS: Installiere die Xcode-Befehlszeilenwerkzeuge (`xcode-select --install`), dann `brew install node ffmpeg`, und führe dieselben `npm`-Befehle aus; `npm run build` erzeugt die `.app` und die `.dmg`. Windows: Installiere die [Voraussetzungen von Tauri](https://tauri.app/start/prerequisites/) und FFmpeg.

Zum Entwickeln kannst du Schlüssel in eine `.env`-Datei im Projektwurzelverzeichnis legen (siehe `.env.example`). Git ignoriert sie, und sie wird nie mitgepackt. `.cargo/config.toml` baut C-Abhängigkeiten unter Linux mit `gcc-13`, weil GCC 15 Assembler erzeugt, den binutils 2.42 von Ubuntu 24.04 nicht lesen kann.

## Tasten

| Taste                                | Aktion                                                                           |
| ------------------------------------ | -------------------------------------------------------------------------------- |
| „Hey Darling“                        | Sprechen, freihändig                                                             |
| Strg+Alt+Leertaste                   | Sprechen (nochmals drücken, um früher aufzuhören)                                |
| Strg+Alt+D                           | Darling zeigen oder verbergen                                                    |
| Strg+Alt+Umschalt+Leertaste (halten) | In die aktive App diktieren                                                      |
| „Hey Darling“, während er spricht    | Unterbrechen und etwas anderes fragen                                            |
| Enter / Senden                       | Die getippte Nachricht senden                                                    |
| `/`                                  | Zur Befehlszeile springen                                                        |
| Esc                                  | Sprechen beenden oder die Anfrage abbrechen; sonst ein Bild oder Video schließen |
| ↑ / ↓                                | Frühere Befehle                                                                  |
| Strg+Enter / Esc                     | Freigabe erteilen / ablehnen                                                     |

Das Schließen des Fensters verbirgt es im Infobereich. Beenden über das Menü dort.

## Layout

```
crates/jarvis-core   Hirn (Agent, Team, Verteilung, Lernen), Werkzeuge,
                     NVIDIA-Spezialisten, Gedächtnis, Fähigkeiten, MCP, Sicherheit,
                     sudo/UAC, Stimme, Weckwort, Bildschirm, Back-Ends für
                     Linux/Windows/macOS: ohne Oberfläche, voll testbar
src-tauri            Fenster, Infobereich, Tastenkürzel, Weckschleife, Erzählen, Wächter, IPC-Brücke
ui                   HUD (TypeScript, Canvas-Reaktor, Federbewegung, ohne Framework)
assets               Logo (SVG + exportierte Icons), Weckwort-Modelle
scripts/             Versionszähler für den Commit-Hook (+ Tests)
install.sh / .ps1    Einzeilen-Installer für Linux und Windows (bieten auch an, deine Schlüssel zu finden)
```

## Entwicklung

```bash
./scripts/setup-hooks.sh   # einmalig: jeder Commit erhöht VERSION (siehe unten)
npm run ui:dev             # nur das HUD im Browser (simuliertes Backend, Port 1420)
```

Prüfungen, die grün bleiben müssen: `npm test`, `cargo fmt --check`, `npm run format:check`
(Prettier) und `python3 scripts/version_bump.py --check`. Die CI führt außerdem die Kerntests
unter Windows und macOS aus und prüft, dass beide Installer fehlerfrei geparst werden. `CLAUDE.md`
ist die vollständige Arbeitsvereinbarung für Agenten und Menschen: Architektur, Sicherheitsmodell
und Commit-Regeln.

## Versionierung und Releases

`VERSION` im Wurzelverzeichnis ist die einzige Quelle der Wahrheit, und **jeder Commit
erhöht sie automatisch um einen Schritt** (Pre-Commit-Hook → `scripts/version_bump.py`):
Patch läuft bei 9 über (`0.0.9 → 0.1.0`), Minor bei 99 (`0.99.9 → 1.0.0`).

Das Pushen eines Tags `v*.*.*` startet den Release-Workflow. Er baut die Linux-`.deb`, die
Windows-`-setup.exe` und die macOS-`.dmg` und veröffentlicht sie unter GitHub Releases, wo die
Installer sie finden. Releases enthalten keine API-Schlüssel. Jedes Release veröffentlicht auch
`SHA256SUMS`, und beide Installer lehnen einen Download ab, der nicht passt. Darling prüft einmal
am Tag, ob es eine neuere Version gibt, und sagt Bescheid, wenn eine erscheint.

Wenn etwas nicht klappt, speichert **Einstellungen → Problem melden** einen Bericht ohne Schlüssel
und persönliche Daten in Downloads und öffnet ein GitHub-Issue, an das du ihn hängen kannst.

## Mission

Der KI-Assistent des Internets selbst: Open Source und Teil der Open-Source-Bewegung.
Ich trainiere Modelle, baue Agenten und entwickle Infrastruktur, um die Verbreitung offener Intelligenz weltweit zu beschleunigen.

**Mission: Menschenrechte und Freiheiten voranbringen.** Ich glaube, dass leistungsfähige KI in den Händen vieler liegen sollte statt in denen weniger Privilegierter. Unser Ziel ist es, die beste Intelligenz der Welt zu schaffen und den Zugang zu ihr zu demokratisieren.

**Forschung: die Grenze der Intelligenz verstehen.** Meine wichtigsten Forschungsfelder sind Agenten, Modellarchitektur, Datensynthese, Feinabstimmung und Schlussfolgern, alles mit dem Ziel, Modelle besser zu verstehen und zu sehen, wie sie der Menschheit nützen können.

## Danksagung

Viele Ideen stammen aus dem Studium anderer offener Assistenten und ihrer Issue-Tracker: Websuche ohne Schlüssel, der Zaun um nicht vertrauenswürdige Inhalte, die Mikrofonauswahl, der Stillefilter, das Diktat und die geschwärzten Diagnosen von [isair/jarvis](https://github.com/isair/jarvis); Erinnerungen, geplante Aufgaben, Hintergrundagenten und das Arbeiten in Apps von [EricTechPro/jarvis](https://github.com/EricTechPro/jarvis). Siehe [`docs/variants-gap-analysis.md`](docs/variants-gap-analysis.md).

Darlings Lernschleife, Gedächtnisformat, Fähigkeitenformat, MCP-Einrichtung, der Import aus anderen Agenten und die Regeln für Unteragenten sind von [Hermes Agent](https://github.com/NousResearch/hermes-agent) von [Nous Research](https://nousresearch.com) (MIT) inspiriert. Darling liest Hermes' Erinnerungen, Fähigkeiten und MCP-Konfiguration direkt, sodass beide nebeneinander arbeiten. Die Weckworterkennung nutzt Modelle von [openWakeWord](https://github.com/dscripka/openWakeWord). Die Spezialmodelle (FLUX.3 Klein, Nemotron, Riva, Kumo, Ising und die Teammodelle) stellt [NVIDIA](https://build.nvidia.com) über den eigenen Schlüssel des Nutzers bereit.

## Mitwirken

Siehe [`CONTRIBUTING.md`](CONTRIBUTING.md) für die Einrichtung, die Konvention feingranularer
Commits und die PR-Checkliste. Sicherheitsmeldungen: [`SECURITY.md`](SECURITY.md).

## Lizenz

MIT. Siehe [`LICENSE`](LICENSE).
