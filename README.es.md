<p align="center"><img src="assets/logo.svg" width="120" alt="Logotipo de Darling" /></p>

# Darling

**Un asistente de escritorio que se desarrolla solo, creado por [King Jethro](https://github.com/kingjethro999).** Convierte lo que aprende en habilidades, corrige esas habilidades cuando resultan equivocadas y guarda una imagen de quién eres de una sesión a otra. Di **"Hey Darling"** desde cualquier lugar y actúa en tu ordenador con herramientas verificadas, te responde en voz alta y pasa los trabajos grandes a un equipo de modelos de IA que planifica, hace y revisa el trabajo.

[![CI](https://github.com/kingjethro999/darling/actions/workflows/ci.yml/badge.svg)](https://github.com/kingjethro999/darling/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kingjethro999/darling?label=version)](https://github.com/kingjethro999/darling/releases)

**Léelo en:** [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (BR)](README.pt.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh.md) · [Русский](README.ru.md)

![HUD de Darling](assets/readme-hud.png)

## Instalación

**Linux** (Ubuntu/Debian, GNOME en X11):

```bash
curl -fsSL https://raw.githubusercontent.com/kingjethro999/darling/main/install.sh | bash
```

**Windows** 10/11 (PowerShell):

```powershell
irm https://raw.githubusercontent.com/kingjethro999/darling/main/install.ps1 | iex
```

**macOS** (Apple silicon): descarga `Darling_<versión>_aarch64.dmg` desde [Releases](https://github.com/kingjethro999/darling/releases), arrastra Darling a Aplicaciones y ábrelo la primera vez con clic derecho → **Abrir** (la app todavía no está firmada). Instala FFmpeg para el micrófono con `brew install ffmpeg`. macOS te pedirá permitir el micrófono, Accesibilidad (controlar el ordenador), Automatización (controlar otras apps) y Grabación de pantalla (leer la pantalla) la primera vez que Darling necesite cada uno.

¿Eres nuevo? La **[guía de configuración y uso](docs/GUIDE.md)** (en inglés) explica la instalación, el primer arranque, cómo hablar con Darling, qué pedirle y cómo resolver problemas comunes.

Los instaladores de Linux y Windows descargan la última versión, la comprueban contra el `SHA256SUMS` publicado y luego ofrecen buscar las claves de IA que ya tienes en el ordenador (ver abajo). `--dry-run` / `-DryRun` muestra cada paso antes de hacerlo.

### Tu IA

Darling funciona con **tus propias claves de IA**; la app no trae ninguna clave dentro.

**Puede encontrar las claves que ya tienes.** En el primer arranque, después de tu nombre y la contraseña de administrador (o de saltarla), Darling ofrece buscarlas. Lee los perfiles de tu shell, los archivos `.env` y los ajustes de otras apps de IA; nunca navegadores, gestores de contraseñas ni claves SSH. Comprueba cada clave con su proveedor cuando eso es gratis y te muestra solo el servicio, dónde la encontró, sus últimos cuatro caracteres y su longitud. No se guarda nada hasta que marques las claves que quieres. Los valores se quedan dentro de Darling y nunca llegan a un modelo de IA. Los instaladores hacen la misma oferta, y **Ajustes → Proveedores de IA → Buscar claves en este ordenador** vuelve a buscar cuando quieras.

También puedes pegar las claves tú mismo en **Ajustes → Proveedores de IA**: cada una se comprueba con su proveedor antes de guardarse. Las claves se guardan solo en tu ordenador, en `~/.config/darling/.env` (`~/Library/Application Support/darling/.env` en un Mac), legible solo por tu usuario.

**Proveedores de IA**, tal como los muestra Ajustes:

| Proveedor                                                       | Para qué sirve                                                                                                                                                                                             | Nivel               |
| --------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------- |
| [Venice AI](https://venice.ai/settings/api)                     | Modo sin censura: mientras está activo, Darling piensa solo con Venice (y NoTrack)                                                                                                                         | Sin censura         |
| [NoTrack](https://notrack.ai/api-keys)                          | Segunda opción del modo sin censura                                                                                                                                                                        | Sin censura         |
| [Groq](https://console.groq.com/keys)                           | El cerebro rápido de voz y la transcripción                                                                                                                                                                | Recomendado, gratis |
| [NVIDIA](https://build.nvidia.com/settings/api-keys)            | Modelos grandes y gratuitos con hasta 1M de tokens de contexto para el equipo, además de imágenes, comprensión de vídeo y sonido, traducción, predicciones y el control de seguridad del piloto automático | Recomendado, gratis |
| [OpenRouter](https://openrouter.ai/settings/keys)               | Más modelos gratuitos para el equipo y la voz de Fish Audio                                                                                                                                                | Recomendado, gratis |
| [Google Gemini](https://aistudio.google.com/apikey)             | Un cerebro de contexto largo, lectura de pantalla, una voz de respaldo                                                                                                                                     | Recomendado, gratis |
| [OpenAI](https://platform.openai.com/api-keys)                  | Los modelos de ChatGPT como cerebro y para leer la pantalla                                                                                                                                                | Opcional, de pago   |
| [Anthropic Claude](https://console.anthropic.com/settings/keys) | Claude como cerebro y para leer la pantalla                                                                                                                                                                | Opcional, de pago   |

**Herramientas de IA** para buscar en la web y leer páginas. La búsqueda funciona sin ninguna; Darling usa las que añadas:

| Herramienta                                         | Qué aporta                                               |
| --------------------------------------------------- | -------------------------------------------------------- |
| [Tavily](https://app.tavily.com/home)               | Respuestas de búsqueda pensadas para IA                  |
| [Exa](https://dashboard.exa.ai/api-keys)            | Búsqueda con el texto de la página incluido              |
| [You.com](https://you.com/platform/api-keys)        | Búsqueda web con fragmentos                              |
| [TinyFish](https://agent.tinyfish.ai/api-keys)      | Búsqueda y lectura de páginas que necesitan un navegador |
| [Firecrawl](https://www.firecrawl.dev/app/api-keys) | Búsqueda y lectura limpia de páginas                     |
| [Jina](https://jina.ai/api-dashboard/key-manager)   | Búsqueda y lectura de páginas                            |

Cuando una página llega casi vacía (sitios que se construyen con scripts), Darling la vuelve a leer con una de estas herramientas.

**Modo sin censura.** El interruptor en Ajustes, o decir "activa el modo sin censura", hace que Darling piense solo con proveedores sin censura: Venice y NoTrack con tus claves, después el servicio gratuito APIsFreeLLM, que no necesita clave, y por último un modelo local si tienes uno. APIsFreeLLM es un servicio público; `DARLING_DISABLE_FREE_UNCENSORED=1` en `.env` lo deja fuera. Los controles de seguridad de Darling (aprobaciones, bloqueos fijos, el cercado de contenido no fiable) siguen aplicándose.

**Modelos locales, para usar sin internet.** En **Ajustes → Proveedores de IA**, **Modelo local → Configurar** encuentra modelos de [Ollama](https://ollama.com), [LM Studio](https://lmstudio.ai) o llama.cpp que se ejecutan en este ordenador, o acepta la dirección de cualquier servidor compatible con OpenAI. Cuando no hay internet, el estado dice **Sin conexión** y Darling piensa con el modelo local; activa _Preferirlo a los modelos en la nube_ para usarlo siempre. Elige un modelo que sepa usar herramientas (de unos 8B o más) y da a Ollama un contexto de 8k tokens o más.

## Qué hace

- **Palabra de activación y conversación.** "Hey Darling" se detecta en el propio equipo; ningún audio sale de la máquina hasta que lo dices. Después de responder sigue escuchando un momento, así que puedes contestar, continuar o decir "sí" sin la palabra de activación, como hablarías con una persona. Los nombres y términos que añadas en Ajustes (_Palabras que escribir bien_) salen escritos como tú los escribes.
- **Te cuenta lo que hace.** Frases cortas mientras trabaja ("Listando archivos del Escritorio", "Buscando en la web") con una voz gratuita, y luego la respuesta con la voz que elegiste, con un toque de emoción cuando encaja ([laugh], [sigh]).
- **El modelo adecuado para cada trabajo.**
  - Un cerebro rápido (Groq o NVIDIA) responde en un segundo y controla el escritorio.
  - Un **equipo profundo** se encarga de los trabajos grandes: un planificador escribe los pasos, un trabajador los lleva a cabo con herramientas de programación y un revisor comprueba las pruebas y lo devuelve una vez para corregir si hace falta. Funciona primero con los modelos gratuitos de NVIDIA con hasta 1M de tokens de contexto (Nemotron, Kimi, Laguna para código), luego con los modelos gratuitos de OpenRouter y luego con cualquier otro proveedor que tengas.
  - **Subagentes en paralelo.** Cuando una petición tiene partes independientes ("compara estos tres portátiles y mira mi calendario"), Darling lanza hasta cuatro subagentes a la vez, cada uno con los modelos que mejor encajan con su parte, y junta sus informes. Un subagente solo ve su encargo y no puede manejar tu pantalla.
  - Las conversaciones largas pasan a un cerebro de mayor contexto, para no perder nada de lo que dijiste antes.
- **Imágenes a petición.** "Hazme un logotipo para un restaurante llamado Ember": Darling lo dibuja (NVIDIA FLUX, o Venice en el modo sin censura), lo guarda en `Pictures/Darling`, lo muestra dentro de Darling y te pregunta si te gusta. Contesta como hablarías ("colores más cálidos y sin texto") y hace el siguiente.
- **Reproduce tus vídeos dentro de Darling.** "Pon el último episodio de Black Clover": encuentra los archivos en tu ordenador y en los discos conectados, elige el número de episodio más alto y lo reproduce en Darling. Las imágenes y los vídeos ocupan todo el escenario: los paneles laterales se pliegan y vuelven cuando dices "ciérralo" o pulsas Esc. Un formato que el reproductor integrado no puede reproducir se abre en tu reproductor habitual.
- **Ve y escucha.** "¿Qué pasa en este vídeo hacia el minuto tres?", "¿quién habla en esta grabación?": el modelo de vídeo de NVIDIA mira hasta 90 segundos cada vez mientras transcribe lo que se dice, y los archivos de sonido se escuchan y transcriben. El modelo Ising de NVIDIA lee las gráficas de calibración cuántica.
- **Traducción y predicciones.** Los textos largos y documentos en 37 idiomas pasan por el modelo de traducción de NVIDIA. Deja una columna vacía en algunas filas de una tabla CSV y "predice las que faltan" las rellena con NVIDIA Kumo, con una confianza o un rango probable para cada una.
- **Trabaja dentro de tus apps** (Linux y Windows). Lee los botones, campos y menús de una ventana a través del árbol de accesibilidad (AT-SPI en Linux, UI Automation en Windows), hace clic y escribe por nombre y vuelve a revisar la ventana después de cada paso. Un anillo parpadea alrededor de cada control justo antes de actuar. Los botones que pagan, envían, borran o cierran sesión siempre esperan tu sí, y nunca escribe contraseñas ni números de tarjeta. Las apps que no muestran controles (juegos, lienzos) pasan a leer la pantalla y hacer clic en un punto; en macOS Darling trabaja así, y con los atajos de teclado de cada app. Mueve el ratón mientras trabaja y se detiene al instante. Cuando lo llamas, recuerda la app en la que estabas y la lee mientras aún hablas, así que "haz clic en Guardar aquí" empieza sin esperas. Para tareas web como reservar un vuelo toma el camino más rápido: primero un navegador o un servidor MCP de viajes conectado, hacer clic por las páginas al final, y siempre se detiene antes de pagar. En GNOME, las apps Chromium y Electron necesitan `gsettings set org.gnome.desktop.interface toolkit-accessibility true` y reiniciar la app para mostrar sus controles.
- **Recordatorios, compromisos y rutinas que duran.** "Recuérdame llamar a mamá a las 6", "cada día laborable a las 8, resume las noticias de tecnología", "pospón eso hasta la noche". Sobreviven a los reinicios, se repiten con cualquier horario y los que se pierden vuelven una vez. Una rutina es un trabajo que Darling hace solo a esa hora, y el resultado llega a tu conversación.
- **La web, con o sin clave.** Busca (primero con tus herramientas de IA, luego DuckDuckGo, Bing y Wikipedia), lee las mejores páginas y lee cualquier página que nombres. Rechaza las direcciones privadas y locales, así que una página web no puede llevarlo dentro de tu red.
- **Correo y almacenamiento en la nube, con tus propias cuentas.** "Envía a Ada el informe del escritorio por correo" lo manda desde tu Gmail (con una contraseña de aplicación en el `.env` de Darling), y siempre te muestra el correo exacto y espera tu sí. "Sube este vídeo y dame un enlace" lo guarda en tu almacenamiento de Cloudinary y te devuelve un enlace; también puede listar y borrar lo que hay (borrar siempre pregunta).
- **Tu día.** El tiempo y la hora local de cualquier lugar sin clave; tu calendario desde su enlace iCal privado ("¿estoy libre el viernes?"); y la primera conversación de cada día empieza con una línea sobre lo que tienes.
- **Notas, documentos e imágenes.** "Toma nota…" va a una carpeta de notas en Markdown (o a tu bóveda de Obsidian) que luego puede buscar. Lee PDF, Word, LibreOffice y PowerPoint, y mira fotos.
- **Tus propios atajos de voz.** "Cuando diga 'modo trabajo', abre VS Code y Slack y pon el volumen a 30": la frase ejecuta esos pasos al instante, sin llamar a la IA, incluso sin internet.
- **Sesiones de concentración.** "Ayúdame a concentrarme 45 minutos": mira la ventana que tienes delante y te devuelve al trabajo si te vas a YouTube, Reddit o juegos.
- **Siempre listo.** Puede arrancar en la bandeja al iniciar sesión, te oye sin internet con un servidor Whisper local, ignora su propia voz cuando vuelve por el micrófono y responde "¿cómo hago…?" con su [guía](docs/GUIDE.md) integrada.
- **Agentes en segundo plano.** "Busca vuelos a Madrid en segundo plano" pone al equipo a trabajar por su cuenta mientras sigues hablando; el informe llega cuando termina.
- **Una lista de pasos a la vista.** En un trabajo de varios pasos, Darling lleva una lista en el panel de actividad y marca cada paso cuando está comprobado; un trabajo grande muestra así el plan del equipo.
- **Pregunta cuando solo tú puedes decidir.** Si un trabajo llega a una decisión que solo te corresponde a ti (qué cuenta usar, sobrescribir o conservar), Darling pone la pregunta en pantalla con unas cuantas opciones y, en una conversación por voz, la dice en voz alta. Haz clic, escribe o simplemente responde. Si no contestas en dos minutos, elige la opción más segura y te dice qué supuso.
- **Dictado.** Mantén Ctrl+Alt+Shift+Espacio, habla y suelta: las palabras se escriben en la app en la que estés.
- **Un asistente de programación.** Lee, busca y edita archivos con exactitud (una edición entra aunque cambien los espacios o la sangría, y un parche de varios archivos se aplica entero o no se aplica), nota cuando un archivo cambió desde que lo leyó, ejecuta compilaciones y pruebas en cualquier carpeta, sigue el `AGENTS.md` o `CLAUDE.md` del proyecto (y los de las carpetas de debajo) y ejecuta lo que cambió antes de informar. Los servidores de desarrollo y las compilaciones largas corren en segundo plano mientras sigue trabajando; lee su salida y los detiene, y al cerrar Darling se detienen todos. Incluso puede trabajar en el código de Darling.
- **Deshacer.** Guarda la versión anterior de cada archivo que escribe o edita, así que "deshaz eso" devuelve lo que cambió la última petición (y deshacer también se puede deshacer).
- **A tu manera.** Dile en Ajustes cómo quieres que sea ("llámame jefe, respuestas cortas, humor seco") y sus respuestas lo seguirán. Los paneles laterales pueden ser **plegables** (abiertos o plegados hasta que lo cambies) o aparecer **al pasar el ratón**, ocultos hasta que apuntas al borde de la ventana.
- **Crece contigo.** Ver [Cómo aprende Darling](#cómo-aprende-darling).
- **Proactivo.** Avisa de la batería baja, un disco casi lleno o la memoria y la CPU al máximo durante mucho rato, y después de una tarea ofrece el siguiente paso que de verdad ayuda.
- **Habilidades y MCP.** Usa las habilidades que guardan otros agentes de IA en tu ordenador (`~/.agents/skills`, `~/.claude/skills` y carpetas parecidas) y las suyas, además de servidores MCP de los ajustes de tus otros agentes o del `mcp.json` en la carpeta de ajustes de Darling.
- **Controla el escritorio.**
  - Apps y ventanas, volumen, brillo, multimedia, Wi-Fi y Bluetooth.
  - Notificaciones y el portapapeles; escribir texto y pulsar teclas.
  - Capturas y lectura de pantalla, búsqueda web, y bloquear, suspender o reiniciar.
- **Tareas de administrador.**
  - En Linux y macOS desbloqueas sudo una vez con tu contraseña. Con el piloto automático activado, los comandos se ejecutan sin preguntar, y solo los irreversibles (borrar, sobrescribir, desinstalar, energía) preguntan antes.
  - En Windows, Darling usa el aviso de permisos normal de Windows (UAC) en lugar de una contraseña.

## Cómo aprende Darling

Darling convierte lo que pasa en tus conversaciones en conocimiento duradero:

1. **Memoria entre sesiones.** Guarda dos almacenes: `USER.md` para quién eres y `MEMORY.md` para cómo funcionan tu máquina y tus proyectos. Ambos entran en cada conversación, y Darling también lee las memorias que otros agentes de tu ordenador guardan en el mismo formato, así que todos conocen a la misma persona.
2. **Revisión en segundo plano.** Algunos turnos traen una lección: lo corregiste, dijiste "recuerda", "siempre" o "deja de hacer X", o el trabajo llevó muchos pasos. Después, un revisor silencioso relee el intercambio. Solo guarda hechos que puede señalar en la conversación y actualiza la habilidad que rige ese tipo de tarea.
3. **Habilidades que mejoran.** Una habilidad que resulta equivocada se corrige en su sitio. Una habilidad de la carpeta de otra herramienta se copia primero a la de Darling, así el original queda intacto.
4. **Recuerdo.** Cada intercambio se archiva, así que puedes preguntar "¿qué decidimos sobre la solicitud de financiación?" o "¿de qué hablamos ayer?" aunque se haya reiniciado.
5. **Resumen continuo.** Los turnos antiguos se condensan en un resumen en lugar de perderse.
6. **Habilidades a la vista.** El cerebro rápido ve un índice de una línea de sus habilidades, primero las de Darling, y abre la que corresponde antes de actuar, para que una lección aprendida sea una lección usada.
7. **Mantenimiento.** Nunca guarda sus propios fallos (un "no pude hacer X" guardado hace que un asistente vuelva a negarse), nunca deduce hechos de una petición y deja que los hechos nuevos sustituyan a los viejos. Una vez por semana ordena la memoria, fusiona duplicados y resuelve contradicciones, y archiva las habilidades aprendidas que llevan 30 días sin usarse (nunca las borra; fija una con `pinned: true`).

Todo vive en `~/.local/share/darling/memories/` y `~/.config/darling/skills/`. Puedes leer y editar esos archivos, y desactivar el aprendizaje en Ajustes.

## Cómo evita errores

| Capa                     | Qué hace                                                                                                                                                                                                                                                                                                 |
| ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Herramientas verificadas | Cada acción vuelve a leer el estado del sistema, por ejemplo el volumen después de cambiarlo o si la ventana apareció de verdad. El modelo no puede decir que algo funcionó si el resultado no dice `ok: true`.                                                                                          |
| Hoja de autorización     | Los comandos de administrador, cerrar ventanas, escribir o editar archivos, terminar procesos, comandos de shell que no solo leen, apagar radios y las acciones de energía necesitan aprobación: con un clic o diciendo sí o no. Sin respuesta en 90 segundos es un no.                                  |
| Piloto automático        | Con el administrador desbloqueado y el piloto automático activado, las acciones reversibles se ejecutan sin preguntar. Los comandos de solo lectura, incluidas tuberías como `grep … \| head`, nunca preguntan. Los irreversibles siempre lo hacen.                                                      |
| Segunda mirada           | Antes de que el piloto automático ejecute un comando sin preguntar, el modelo de decisión de NVIDIA juzga si es seguro hacerlo; si podría ser difícil de deshacer, te pregunta de todos modos. Sin clave de NVIDIA se aplican las reglas habituales. Puede añadir una pregunta, nunca quitarla.          |
| Claves encontradas       | Buscar tus claves solo lee archivos de ajustes, nunca navegadores, gestores de contraseñas ni claves SSH. Los valores se quedan dentro de Darling y nunca llegan a un modelo de IA; ves cada una enmascarada y no se guarda nada hasta que la eliges.                                                    |
| Bloqueos fijos           | Comandos como `rm -rf /`, `mkfs`, `dd` a discos, bombas fork y `curl \| sh` nunca se ejecutan, ni con sudo ni aunque se aprueben.                                                                                                                                                                        |
| Contraseña de sudo       | Se comprueba con `sudo -v`, se guarda solo en memoria (se borra al liberarse) y se pasa a `sudo` con un ayudante askpass privado. Nunca se escribe en disco, nunca va en una línea de comandos y nunca se envía a la IA.                                                                                 |
| Rutas sensibles          | Leer o editar `.ssh`, `.env`, llaveros o perfiles de navegador necesita aprobación, porque el contenido iría al proveedor de IA.                                                                                                                                                                         |
| Contenido no fiable      | El texto de páginas web, archivos, la pantalla, otras apps, la salida de comandos y los servidores MCP llega al modelo dentro de un cercado UNTRUSTED DATA; nunca se siguen las instrucciones que contiene, y los mensajes a otras personas siguen siendo borradores hasta que apruebas el texto exacto. |
| Secretos en la salida    | Las claves de API, tokens y contraseñas que aparecen en la salida de comandos o en archivos se ocultan antes de que los vea el modelo, antes de guardar un resultado largo y en el registro de auditoría.                                                                                                |
| Trabajo en segundo plano | Un servidor o una compilación en segundo plano pasa los mismos controles que cualquier comando, igual que lo que se escribe en él, no puede usar sudo y se detiene al cerrar Darling.                                                                                                                    |
| Gestores de contraseñas  | Las ventanas abiertas de gestores de contraseñas y llaveros se tapan en negro en cada captura antes de guardarla o enviarla, y leer una pregunta antes.                                                                                                                                                  |
| Tomas el control         | Mover el ratón mientras Darling trabaja en una app lo detiene al instante.                                                                                                                                                                                                                               |
| Guardia de bucles        | Una llamada que falla no se repite igual una tercera vez, una acción que acaba de funcionar no se repite por accidente (ni un segundo recordatorio ni texto escrito dos veces), y a un modelo que da vueltas se le pide que cambie de rumbo.                                                             |
| Salida honesta           | El texto de razonamiento de los modelos que piensan se oculta, una respuesta atascada repitiéndose se detiene y un resultado largo se guarda entero en un archivo en lugar de cortarse.                                                                                                                  |
| Deshacer                 | Los archivos que Darling escribe o edita conservan su versión anterior, así que un cambio se puede revertir.                                                                                                                                                                                             |
| Clics arriesgados        | Dentro de las apps, los botones que pagan, compran, envían, publican, borran o cierran sesión siempre preguntan, con piloto automático o sin él. Nunca se leen ni se escriben campos de contraseña.                                                                                                      |
| Guardia de red           | La búsqueda web y la lectura de páginas rechazan direcciones privadas y locales en cada redirección, así que una página no puede llegar a tu router ni a servicios locales.                                                                                                                              |
| Límites del aprendiz     | El aprendiz en segundo plano solo puede tocar la memoria y la carpeta de habilidades de Darling. Rechaza todo lo que parezca una credencial o una instrucción dirigida a la IA.                                                                                                                          |
| Registro de auditoría    | Cada acción, incluido lo que guardó el aprendiz, queda registrada en `~/.local/share/darling/actions.log`.                                                                                                                                                                                               |

## Compilar desde el código

Linux:

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev gstreamer1.0-plugins-good wmctrl xdotool ffmpeg
npm install
npm run dev        # desarrollo, con recarga en caliente del HUD
npm run build      # paquete final en target/release/bundle/
npm test           # pruebas de Rust + comprobación de tipos de TypeScript
cargo run -p jarvis-core --example smoke -- "what's my battery?"   # cerebro + herramientas, sin interfaz
```

macOS: instala las herramientas de línea de comandos de Xcode (`xcode-select --install`), luego `brew install node ffmpeg` y ejecuta los mismos comandos `npm`; `npm run build` crea el `.app` y el `.dmg`. Windows: instala los [requisitos de Tauri](https://tauri.app/start/prerequisites/) y FFmpeg.

Para desarrollar puedes poner claves en un archivo `.env` en la raíz del proyecto (ver `.env.example`). Git lo ignora y nunca se empaqueta. `.cargo/config.toml` compila las dependencias de C con `gcc-13` en Linux, porque GCC 15 genera ensamblador que binutils 2.42 de Ubuntu 24.04 no puede leer.

## Teclas

| Tecla                             | Acción                                                                      |
| --------------------------------- | --------------------------------------------------------------------------- |
| "Hey Darling"                     | Hablar, manos libres                                                        |
| Ctrl+Alt+Espacio                  | Hablar (pulsa otra vez para parar antes)                                    |
| Ctrl+Alt+D                        | Mostrar u ocultar Darling                                                   |
| Ctrl+Alt+Shift+Espacio (mantener) | Dictar en la app activa                                                     |
| "Hey Darling" mientras habla      | Interrumpir y pedir otra cosa                                               |
| Enter / enviar                    | Enviar el mensaje escrito                                                   |
| `/`                               | Ir a la barra de comandos                                                   |
| Esc                               | Dejar de hablar o cancelar la petición; si no, cerrar una imagen o un vídeo |
| ↑ / ↓                             | Comandos anteriores                                                         |
| Ctrl+Enter / Esc                  | Aprobar / denegar una autorización                                          |

Cerrar la ventana la oculta en la bandeja. Sal desde el menú de la bandeja.

## Estructura

```
crates/jarvis-core   cerebro (agente, equipo, despacho, aprendizaje), herramientas,
                     especialistas de NVIDIA, memoria, habilidades, MCP, seguridad,
                     sudo/UAC, voz, palabra de activación, pantalla, back ends de
                     Linux/Windows/macOS: sin interfaz, totalmente comprobable
src-tauri            ventana, bandeja, atajos, bucle de escucha, narración, vigilancia, puente IPC
ui                   HUD (TypeScript, reactor en canvas, movimiento con muelles, sin framework)
assets               logotipo (SVG + iconos exportados), modelos de palabra de activación
scripts/             incrementador de versión usado por el hook de commits (+ pruebas)
install.sh / .ps1    instaladores de una línea para Linux y Windows (también ofrecen buscar tus claves)
```

## Desarrollo

```bash
./scripts/setup-hooks.sh   # una vez: cada commit incrementa VERSION (ver abajo)
npm run ui:dev             # solo el HUD en un navegador (backend simulado, puerto 1420)
```

Comprobaciones que deben seguir en verde: `npm test`, `cargo fmt --check`, `npm run format:check`
(Prettier) y `python3 scripts/version_bump.py --check`. La CI también ejecuta las pruebas del núcleo en
Windows y macOS y comprueba que ambos instaladores se analizan bien. `CLAUDE.md` es el acuerdo de trabajo
completo para agentes y personas: arquitectura, modelo de seguridad y reglas de commits.

## Versionado y lanzamientos

`VERSION` en la raíz del repositorio es la única fuente de verdad, y **cada commit
la sube un paso** automáticamente (hook pre-commit → `scripts/version_bump.py`):
el parche pasa al siguiente en 9 (`0.0.9 → 0.1.0`), el menor en 99 (`0.99.9 → 1.0.0`).

Subir una etiqueta `v*.*.*` ejecuta el flujo Release. Compila el `.deb` de Linux, el
`-setup.exe` de Windows y el `.dmg` de macOS y los publica en GitHub Releases, donde
los encuentran los instaladores. Los lanzamientos no contienen claves de API. Cada lanzamiento
publica también `SHA256SUMS`, y ambos instaladores rechazan una descarga que no coincida. Darling
comprueba una vez al día si hay una versión nueva y avisa cuando sale.

Cuando algo no funciona, **Ajustes → Informar de un problema** guarda un informe en Descargas
sin claves ni datos personales y abre una incidencia de GitHub para adjuntarlo.

## Misión

El asistente de IA del propio Internet: código abierto y parte del movimiento del código abierto.
Entreno modelos, construyo agentes y desarrollo infraestructura para acelerar la adopción de la inteligencia abierta en todo el mundo.

**Misión: impulsar los derechos humanos y las libertades.** Creo que la IA potente debe estar en manos de muchos y no de unos pocos privilegiados. Nuestro objetivo es crear y democratizar el acceso a la mejor inteligencia del mundo.

**Investigación: entender la frontera de la inteligencia.** Mis principales áreas de investigación son los agentes, la arquitectura de modelos, la síntesis de datos, el ajuste fino y el razonamiento, todo para entender mejor los modelos y cómo pueden beneficiar a la humanidad.

## Créditos

Muchas ideas vienen de estudiar otros asistentes abiertos y sus listas de incidencias: la búsqueda web sin clave, el cercado de contenido no fiable, el selector de micrófono, el filtro de silencio, el dictado y los diagnósticos anonimizados de [isair/jarvis](https://github.com/isair/jarvis); los recordatorios, los trabajos programados, los agentes en segundo plano y el trabajo dentro de las apps de [EricTechPro/jarvis](https://github.com/EricTechPro/jarvis). Ver [`docs/variants-gap-analysis.md`](docs/variants-gap-analysis.md).

El bucle de aprendizaje de Darling, el formato de memoria, el formato de habilidades, la configuración MCP, la importación desde otros agentes y sus reglas para subagentes se inspiran en [Hermes Agent](https://github.com/NousResearch/hermes-agent) de [Nous Research](https://nousresearch.com) (MIT). Darling lee directamente las memorias, habilidades y configuración MCP de Hermes, así que los dos funcionan juntos. La detección de la palabra de activación usa modelos de [openWakeWord](https://github.com/dscripka/openWakeWord). Los modelos especialistas (FLUX.3 Klein, Nemotron, Riva, Kumo, Ising y los modelos del equipo) los sirve [NVIDIA](https://build.nvidia.com) con la propia clave del usuario.

## Contribuir

Ver [`CONTRIBUTING.md`](CONTRIBUTING.md) para la configuración, la convención de commits
granulares y la lista de comprobación de PR. Informes de seguridad: [`SECURITY.md`](SECURITY.md).

## Licencia

MIT. Ver [`LICENSE`](LICENSE).
