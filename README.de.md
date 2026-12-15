<p align="center"><img src="assets/logo.svg" width="120" alt="Darling-Logo" /></p>

# Darling

> **Note:** this translation predates Darling's installers, Windows support, deep team and learning loop. The [English README](README.md) is current.

Ein nativer Linux-Desktop-Assistent mit HUD-Oberfläche und echter Kontrolle über die Maschine. Sagen Sie **„Hey Darling"** von überall. Gebaut mit Tauri 2: ein Rust-Backend in der System-WebKit-Ansicht, sodass es schnell startet und wenig Speicher braucht.

[![CI](https://github.com/kingjethro999/darling/actions/workflows/ci.yml/badge.svg)](https://github.com/kingjethro999/darling/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kingjethro999/darling?label=version)](https://github.com/kingjethro999/darling/tags)

**Lesen Sie dies auf:** [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (BR)](README.pt.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh.md) · [Русский](README.ru.md)

![Darling-HUD](assets/readme-hud.png)

## Was es tut

- **Wake-Word und Stimme.** „Hey Darling" wird auf dem Gerät erkannt (openWakeWord-Modelle auf ONNX Runtime; kein Audio verlässt die Maschine, bis Sie es gesagt haben). Alles, was Sie direkt nach der Wake-Phrase sagen, wird behalten, und das Zuhören endet, wenn Sie aufhören zu sprechen. Strg+Alt+Leertaste startet das Zuhören ebenfalls.
- **Es spricht zurück.** Antworten werden gesprochen, sobald sie fertig sind — eine Sprachanfrage pro Antwort, um das kostenlose Cloud-Sprachkontingent einzuhalten — mit Fish Audio über OpenRouter, mit der Systemstimme (`spd-say`) als automatischem Fallback. Es gibt drei Stimmen (weiblich, männlich, freundlich). Wechseln Sie in den Einstellungen, oder sagen Sie einfach „switch to the male voice".
- **Es steuert den Desktop.** Es kann Apps und Fenster öffnen, fokussieren, schließen und anordnen; Lautstärke, Helligkeit und Stummschaltung setzen; Mediaplayer steuern; WLAN, Bluetooth, Timer, Benachrichtigungen und Zwischenablage verwalten; Text tippen und Tasten drücken; Dateien und URLs öffnen; sperren, in den Ruhezustand versetzen oder neu starten.
- **Admin-Aufgaben.** Es kann Pakete installieren, Updates ausführen und Systemeinstellungen mit sudo ändern. Sie schalten es mit Ihrem Passwort frei, und jeder Befehl braucht weiterhin Ihre Zustimmung.
- **Es sieht und sucht.** Es kann Ihren Bildschirm über einen Screenshot lesen, der an ein Vision-Modell gesendet wird, und über Tavily im Web suchen.
- **Zentrierter Composer.** Eine schwebende Pille in der Mitte unten (Mikrofon, Eingabe, Sprachschalter, Senden) — der eine offensichtliche Ort zum Sprechen oder Tippen, in jedem Fensterzustand.
- **Live-Telemetrie.** CPU, Speicher, Datenträger, Netzwerk, Akku, Lautstärke und Helligkeit, mit Schiebereglern, die Sie direkt ziehen können.

## Wie es Fehler vermeidet

| Ebene               | Was sie tut                                                                                                                                                                                                                                                                                                                                                        |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Verifizierte Tools  | Jede Aktion liest den Systemzustand zurück, zum Beispiel die Lautstärke nach dem Setzen oder ob das Fenster tatsächlich erschien. Das Modell darf Erfolg nur behaupten, wenn das Ergebnis `ok: true` sagt.                                                                                                                                                         |
| Autorisierungsblatt | Admin-Befehle (sudo), das Schließen von Fenstern, das Schreiben von Dateien, das Beenden von Prozessen, nicht-nur-lesende Shell-Befehle, das Ausschalten von Funkgeräten und Energieaktionen brauchen Ihre Zustimmung. Das Blatt verweigert nach 90 Sekunden ohne Antwort.                                                                                         |
| Harte Blockaden     | Befehle wie `rm -rf /`, `mkfs`, `dd` auf Datenträger, Fork-Bomben und `curl \| sh` werden nie ausgeführt, auch nicht mit sudo, auch nicht bei Zustimmung.                                                                                                                                                                                                          |
| Sudo-Passwort       | Wird beim Start von Darling gefragt und mit `sudo -v` geprüft. Es bleibt nur im Speicher (beim Freigeben genullt) und wird über einen privaten Askpass-Helfer an `sudo` übergeben. Es wird nie auf Platte geschrieben, nie auf eine Kommandozeile gelegt und nie an die KI gesendet. Es wird vergessen, wenn Darling beendet wird oder Sie auf den Schild klicken. |
| Sensible Pfade      | Das Lesen von `.ssh`, `.env`, Schlüsselbunden oder Browserprofilen braucht Zustimmung, weil der Inhalt an den KI-Anbieter ginge.                                                                                                                                                                                                                                   |
| Lokaler Fast-Path   | Eindeutige Befehle wie „volume 30", „mute", „next song", „open firefox" oder „lock" laufen lokal in etwa 100 ms, ganz ohne Modell.                                                                                                                                                                                                                                 |
| Provider-Fallback   | Versucht zuerst Groq, dann Gemini, NVIDIA und OpenRouter. Er wechselt den Provider nur, bevor Text gezeigt wurde.                                                                                                                                                                                                                                                  |
| Audit-Log           | Jede Aktion wird in `~/.local/share/darling/actions.log` aufgezeichnet.                                                                                                                                                                                                                                                                                            |

## Einrichtung

Systempakete (einmalig):

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev gstreamer1.0-plugins-good wmctrl xdotool ffmpeg
```

Schlüssel werden aus `.env` in diesem Ordner gelesen oder aus `~/.config/darling/.env` bei einer installierten Version:

| Variable                                                 | Verwendet für                                                 |
| -------------------------------------------------------- | ------------------------------------------------------------- |
| `GROQ_API_KEY`, `GROQ_MODEL`                             | Hauptgehirn und Sprachtranskription (für Stimme erforderlich) |
| `GEMINI_API_KEY`, `NVIDIA_API_KEY`, `OPENROUTER_API_KEY` | Fallback-Gehirne; OpenRouter stellt auch die Stimme bereit    |
| `TAVILY_API_KEY`                                         | Websuche                                                      |
| `DARLING_TTS`                                            | `cloud` (Standard), `system` (spd-say) oder `off`             |

Ihr Name, Ihre Stimme und Ihre Schalter werden in `~/.config/darling/prefs.json` gespeichert. Das Passwort wird dort oder sonstwo nie gespeichert.

Die Wake-Word-Modelle liegen in `assets/` (`melspectrogram.onnx`, `embedding_model.onnx`, `hey_darling.onnx` + `.data`) und werden in Release-Builds mitgeliefert.

## Ausführen

```bash
npm install
npm run dev        # Entwicklung, mit Hot-Reload für das HUD
npm run build      # Release-.deb in target/release/bundle/deb/
npm test           # Rust-Unit-Tests + TypeScript-Typprüfung
cargo run -p jarvis-core --example smoke -- "what's my battery?"   # Gehirn + Tools, keine UI
```

`.cargo/config.toml` baut C-Abhängigkeiten mit `gcc-13`. Das GCC 15 dieser Maschine erzeugt Assembler, den binutils 2.42 von Ubuntu 24.04 nicht lesen kann.

## Tasten

| Taste              | Aktion                                           |
| ------------------ | ------------------------------------------------ |
| „Hey Darling"      | Sprechen, freihändig                             |
| Strg+Alt+Leertaste | Sprechen (erneut drücken zum frühen Stopp)       |
| Strg+Alt+D         | Darling ein- oder ausblenden                     |
| Enter / Senden     | Getippte Nachricht senden                        |
| `/`                | Kommandozeile fokussieren                        |
| Esc                | Sprechen stoppen oder aktuelle Anfrage abbrechen |
| ↑ / ↓              | Vorherige Befehle                                |
| Strg+Enter / Esc   | Autorisierung genehmigen / ablehnen              |

Das Schließen des Fensters versteckt es in der Ablage. Beenden Sie Darling über das Ablagemenü.

## Layout

```
crates/jarvis-core   Gehirn, Tools, Sicherheit, sudo, Stimme, Wake-Word, Bildschirmaufnahme — keine UI, voll testbar
src-tauri            Fenster, Ablage, Tastenkürzel, Wake-Loop, IPC-Brücke
ui                   HUD (TypeScript, Canvas-Reactor, Federbewegung — kein Framework)
assets               Logo (SVG + exportierte Icons), Wake-Word-Modelle
scripts/             Versionsbumper für den Commit-Hook (+ Tests)
.githooks/           versionierte Git-Hooks (aktivieren über scripts/setup-hooks.sh)
```

## Entwicklung

```bash
./scripts/setup-hooks.sh   # einmalig: jeder Commit erhöht VERSION (siehe unten)
npm run ui:dev             # nur HUD im Browser (Mock-Backend, Port 1420)
```

Checks, die grün bleiben müssen: `npm test`, `cargo fmt --check` und
`python3 scripts/version_bump.py --check` (alle gespiegelten Versionen synchron).
Die Datei `CLAUDE.md` ist die vollständige Arbeitsvereinbarung für Agenten und Menschen —
Architektur, Sicherheitsmodell und Commit-Regeln inklusive.

## Versionierung & Releases

`VERSION` im Repo-Root ist die einzige Wahrheitsquelle, und **jeder Commit
erhöht sie automatisch um einen Schritt** (Pre-Commit-Hook -> `scripts/version_bump.py`,
gespiegelt in Cargo-, npm- und Tauri-Konfigurationen):

- Patch trägt bei 9: `0.0.9 -> 0.1.0`
- Minor trägt bei 99: `0.99.9 -> 1.0.0`
- also ist Commit 1 `v0.0.1` und Commit 10 `v0.1.0`

Tags werden manuell an Meilensteinen erstellt; das Pushen eines `v*.*.*`-Tags startet den
Release-Workflow, der das `.deb` baut und ein GitHub-Release veröffentlicht. Vollständige Regeln:
[`CLAUDE.md`](CLAUDE.md#versioning-the-rules--follow-exactly).

## Mitwirken

Siehe [`CONTRIBUTING.md`](CONTRIBUTING.md) für Einrichtung, die Granular-Commit-Konvention
und die PR-Checkliste. Sicherheitsmeldungen: [`SECURITY.md`](SECURITY.md).

## Lizenz

MIT — siehe [`LICENSE`](LICENSE).
