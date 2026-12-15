<p align="center"><img src="assets/logo.svg" width="120" alt="Logotipo de Darling" /></p>

# Darling

> **Note:** this translation predates Darling's installers, Windows support, deep team and learning loop. The [English README](README.md) is current.

Un asistente de escritorio nativo para Linux con interfaz HUD y control real sobre la máquina. Di **"Hey Darling"** desde cualquier lugar. Construido con Tauri 2: un backend en Rust en la vista WebKit del sistema, para que arranque rápido y consuma poca memoria.

[![CI](https://github.com/kingjethro999/darling/actions/workflows/ci.yml/badge.svg)](https://github.com/kingjethro999/darling/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kingjethro999/darling?label=version)](https://github.com/kingjethro999/darling/tags)

**Lee esto en:** [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (BR)](README.pt.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh.md) · [Русский](README.ru.md)

![HUD de Darling](assets/readme-hud.png)

## Qué hace

- **Palabra de activación y voz.** "Hey Darling" se detecta en el dispositivo (modelos openWakeWord en ONNX Runtime; el audio no sale de la máquina hasta que lo has dicho). Todo lo que digas justo después de la frase de activación se conserva, y la escucha se detiene cuando dejas de hablar. Ctrl+Alt+Espacio también inicia la escucha.
- **Habla en respuesta.** Las respuestas se pronuncian en voz alta en cuanto están completas —una solicitud de voz por respuesta, para respetar la cuota gratuita de voz en la nube— con Fish Audio a través de OpenRouter, y con la voz del sistema (`spd-say`) como respaldo automático. Hay tres voces (femenina, masculina, amable). Cámbialas en Ajustes, o simplemente di "switch to the male voice".
- **Controla el escritorio.** Puede abrir, enfocar, cerrar y ordenar aplicaciones y ventanas; ajustar volumen, brillo y silencio; controlar reproductores multimedia; gestionar Wi-Fi, Bluetooth, temporizadores, notificaciones y el portapapeles; escribir texto y pulsar teclas; abrir archivos y URL; bloquear, suspender o reiniciar.
- **Tareas de administración.** Puede instalar paquetes, ejecutar actualizaciones y cambiar ajustes del sistema con sudo. Lo desbloqueas con tu contraseña, y cada comando sigue necesitando tu aprobación.
- **Ve y busca.** Puede leer tu pantalla mediante una captura enviada a un modelo de visión, y buscar en la web a través de Tavily.
- **Compositor centrado.** Una píldora flotante en el centro inferior (micrófono, entrada de texto, conmutador de voz, enviar): el único lugar obvio para hablar o escribir, en cualquier estado de la ventana.
- **Telemetría en vivo.** CPU, memoria, disco, red, batería, volumen y brillo, con controles deslizantes que puedes arrastrar directamente.

## Cómo evita errores

| Capa                     | Qué hace                                                                                                                                                                                                                                                                                                                     |
| ------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Herramientas verificadas | Cada acción vuelve a leer el estado del sistema; por ejemplo, el volumen después de ajustarlo o si la ventana apareció realmente. El modelo no puede afirmar éxito salvo que el resultado diga `ok: true`.                                                                                                                   |
| Hoja de autorización     | Los comandos de administración (sudo), cerrar ventanas, escribir archivos, terminar procesos, comandos de shell que no son de solo lectura, apagar radios y acciones de energía necesitan tu aprobación. La hoja deniega a los 90 segundos sin respuesta.                                                                    |
| Bloqueos absolutos       | Comandos como `rm -rf /`, `mkfs`, `dd` sobre discos, bombas de fork y `curl \| sh` nunca se ejecutan, ni siquiera con sudo ni aunque se aprueben.                                                                                                                                                                            |
| Contraseña de sudo       | Se pide al iniciar Darling y se comprueba con `sudo -v`. Se guarda solo en memoria (se pone a cero al liberarla) y se pasa a `sudo` mediante un ayudante askpass privado. Nunca se escribe en disco, nunca va en una línea de comandos y nunca se envía a la IA. Se olvida al salir de Darling o al hacer clic en el escudo. |
| Rutas sensibles          | Leer `.ssh`, `.env`, llaveros o perfiles de navegador necesita aprobación, porque el contenido se enviaría al proveedor de IA.                                                                                                                                                                                               |
| Ruta rápida local        | Comandos inequívocos como "volume 30", "mute", "next song", "open firefox" o "lock" se ejecutan en local en unos 100 ms, sin intervención del modelo.                                                                                                                                                                        |
| Respaldo de proveedor    | Primero prueba Groq, luego Gemini, NVIDIA y OpenRouter. Solo cambia de proveedor antes de mostrar cualquier texto.                                                                                                                                                                                                           |
| Registro de auditoría    | Cada acción se registra en `~/.local/share/darling/actions.log`.                                                                                                                                                                                                                                                             |

## Instalación

Paquetes del sistema (una sola vez):

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev gstreamer1.0-plugins-good wmctrl xdotool ffmpeg
```

Las claves se leen desde `.env` en esta carpeta, o desde `~/.config/darling/.env` en una instalación empaquetada:

| Variable                                                 | Para qué se usa                                                  |
| -------------------------------------------------------- | ---------------------------------------------------------------- |
| `GROQ_API_KEY`, `GROQ_MODEL`                             | Cerebro principal y transcripción de voz (necesario para la voz) |
| `GEMINI_API_KEY`, `NVIDIA_API_KEY`, `OPENROUTER_API_KEY` | Cerebros de respaldo; OpenRouter también proporciona la voz      |
| `TAVILY_API_KEY`                                         | Búsqueda web                                                     |
| `DARLING_TTS`                                            | `cloud` (predeterminado), `system` (spd-say) o `off`             |

Tu nombre, voz y opciones se guardan en `~/.config/darling/prefs.json`. La contraseña nunca se guarda ahí ni en ningún otro sitio.

Los modelos de la palabra de activación están en `assets/` (`melspectrogram.onnx`, `embedding_model.onnx`, `hey_darling.onnx` + `.data`) y se incluyen en las compilaciones de lanzamiento.

## Ejecución

```bash
npm install
npm run dev        # desarrollo, con recarga en caliente del HUD
npm run build      # .deb de lanzamiento en target/release/bundle/deb/
npm test           # pruebas unitarias de Rust + comprobación de tipos de TypeScript
cargo run -p jarvis-core --example smoke -- "what's my battery?"   # cerebro + herramientas, sin interfaz
```

`.cargo/config.toml` compila las dependencias en C con `gcc-13`. El GCC 15 de esta máquina emite ensamblador que binutils 2.42 de Ubuntu 24.04 no puede leer.

## Teclas

| Tecla            | Acción                                        |
| ---------------- | --------------------------------------------- |
| "Hey Darling"    | Hablar, con manos libres                      |
| Ctrl+Alt+Espacio | Hablar (pulsa de nuevo para detener antes)    |
| Ctrl+Alt+D       | Mostrar u ocultar Darling                     |
| Enter / enviar   | Enviar el mensaje escrito                     |
| `/`              | Enfocar la barra de comandos                  |
| Esc              | Detener la voz o cancelar la solicitud actual |
| ↑ / ↓            | Comandos anteriores                           |
| Ctrl+Enter / Esc | Aprobar / denegar una autorización            |

Cerrar la ventana la oculta en la bandeja. Sal de Darling desde el menú de la bandeja.

## Estructura

```
crates/jarvis-core   cerebro, herramientas, seguridad, sudo, voz, palabra de activación, captura de pantalla — sin interfaz, totalmente probables
src-tauri            ventana, bandeja, atajos, bucle de activación, puente IPC
ui                   HUD (TypeScript, reactor en canvas, movimiento con muelles — sin framework)
assets               logotipo (SVG + iconos exportados), modelos de la palabra de activación
scripts/             incrementador de versión usado por el hook de commit (+ pruebas)
.githooks/           hooks de git versionados (actívalos con scripts/setup-hooks.sh)
```

## Desarrollo

```bash
./scripts/setup-hooks.sh   # una sola vez: cada commit incrementa VERSION (ver abajo)
npm run ui:dev             # solo el HUD en un navegador (backend simulado, puerto 1420)
```

Comprobaciones que deben mantenerse en verde: `npm test`, `cargo fmt --check` y
`python3 scripts/version_bump.py --check` (todas las versiones espejadas en sincronía).
El archivo `CLAUDE.md` es el acuerdo de trabajo completo para agentes y humanos:
arquitectura, modelo de seguridad y reglas de commit incluidos.

## Versionado y lanzamientos

`VERSION` en la raíz del repo es la única fuente de verdad, y **cada commit
lo incrementa en un paso** automáticamente (hook pre-commit -> `scripts/version_bump.py`,
reflejado en las configuraciones de Cargo, npm y Tauri):

- el parche lleva al 9: `0.0.9 -> 0.1.0`
- el menor lleva al 99: `0.99.9 -> 1.0.0`
- así, el commit 1 es `v0.0.1` y el commit 10 es `v0.1.0`

Las etiquetas se crean manualmente en hitos; enviar una etiqueta `v*.*.*` ejecuta el
flujo de Release, que compila el `.deb` y publica una release de GitHub. Reglas completas:
[`CLAUDE.md`](CLAUDE.md#versioning-the-rules--follow-exactly).

## Contribución

Consulta [`CONTRIBUTING.md`](CONTRIBUTING.md) para instalación, la convención de commits granulares
y la lista de verificación de PR. Informes de seguridad: [`SECURITY.md`](SECURITY.md).

## Licencia

MIT — consulta [`LICENSE`](LICENSE).
