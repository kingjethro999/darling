<p align="center"><img src="assets/logo.svg" width="120" alt="Logotipo do Darling" /></p>

# Darling

> **Note:** this translation predates Darling's installers, Windows support, deep team and learning loop. The [English README](README.md) is current.

Um assistente de desktop nativo para Linux, com interface HUD e controle real sobre a máquina. Diga **"Hey Darling"** de qualquer lugar. Construído com Tauri 2: um backend em Rust na visualização WebKit do sistema, para iniciar rápido e usar pouca memória.

[![CI](https://github.com/kingjethro999/darling/actions/workflows/ci.yml/badge.svg)](https://github.com/kingjethro999/darling/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kingjethro999/darling?label=version)](https://github.com/kingjethro999/darling/tags)

**Leia isto em:** [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (BR)](README.pt.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh.md) · [Русский](README.ru.md)

![HUD do Darling](assets/readme-hud.png)

## O que ele faz

- **Palavra de ativação e voz.** "Hey Darling" é detectado no dispositivo (modelos openWakeWord no ONNX Runtime; nenhum áudio sai da máquina até você dizê-lo). O que você disser logo após a frase de ativação é mantido, e a escuta para quando você para de falar. Ctrl+Alt+Espaço também inicia a escuta.
- **Fala de volta.** As respostas são faladas assim que ficam prontas — uma solicitação de voz por resposta, para respeitar a cota gratuita de voz na nuvem — usando Fish Audio via OpenRouter, com a voz do sistema (`spd-say`) como fallback automático. Há três vozes (feminina, masculina, amigável). Troque nas Configurações, ou apenas diga "switch to the male voice".
- **Controla a área de trabalho.** Ele pode abrir, focar, fechar e organizar aplicativos e janelas; definir volume, brilho e mudo; controlar reprodutores de mídia; gerenciar Wi-Fi, Bluetooth, temporizadores, notificações e a área de transferência; digitar texto e pressionar teclas; abrir arquivos e URLs; bloquear, suspender ou reiniciar.
- **Tarefas de administrador.** Ele pode instalar pacotes, executar atualizações e alterar configurações do sistema com sudo. Você desbloqueia com sua senha, e cada comando ainda precisa da sua aprovação.
- **Vê e busca.** Ele pode ler sua tela por meio de uma captura enviada a um modelo de visão, e buscar na web via Tavily.
- **Composer centralizado.** Uma pílula flutuante no centro inferior (microfone, entrada de texto, alternância de voz, enviar) — o único lugar óbvio para falar ou digitar, em qualquer estado da janela.
- **Telemetria ao vivo.** CPU, memória, disco, rede, bateria, volume e brilho, com controles deslizantes que você pode arrastar diretamente.

## Como ele evita erros

| Camada                  | O que faz                                                                                                                                                                                                                                                                                                                     |
| ----------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Ferramentas verificadas | Cada ação lê o estado do sistema de volta; por exemplo, o volume depois de definido ou se a janela realmente apareceu. O modelo não pode afirmar sucesso a menos que o resultado diga `ok: true`.                                                                                                                             |
| Folha de autorização    | Comandos de administrador (sudo), fechar janelas, escrever arquivos, encerrar processos, comandos de shell que não são somente leitura, desligar rádios e ações de energia precisam da sua aprovação. A folha nega após 90 segundos sem resposta.                                                                             |
| Bloqueios absolutos     | Comandos como `rm -rf /`, `mkfs`, `dd` para discos, bombas de fork e `curl \| sh` nunca são executados, nem com sudo, nem mesmo aprovados.                                                                                                                                                                                    |
| Senha do sudo           | Pedida quando o Darling inicia e verificada com `sudo -v`. Ela é mantida apenas em memória (zerada ao ser liberada) e passada ao `sudo` por um auxiliar askpass privado. Nunca é escrita em disco, nunca vai em uma linha de comando e nunca é enviada à IA. É esquecida quando o Darling sai ou quando você clica no escudo. |
| Caminhos sensíveis      | Ler `.ssh`, `.env`, chaveiros ou perfis de navegador precisa de aprovação, porque o conteúdo iria para o provedor de IA.                                                                                                                                                                                                      |
| Caminho rápido local    | Comandos inequívocos como "volume 30", "mute", "next song", "open firefox" ou "lock" rodam localmente em cerca de 100 ms, sem modelo envolvido.                                                                                                                                                                               |
| Fallback de provedor    | Tenta o Groq primeiro, depois Gemini, NVIDIA e OpenRouter. Ele só troca de provedor antes que qualquer texto seja exibido.                                                                                                                                                                                                    |
| Log de auditoria        | Cada ação é registrada em `~/.local/share/darling/actions.log`.                                                                                                                                                                                                                                                               |

## Configuração

Pacotes do sistema (uma vez):

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev gstreamer1.0-plugins-good wmctrl xdotool ffmpeg
```

As chaves são lidas de `.env` nesta pasta, ou de `~/.config/darling/.env` em uma instalação empacotada:

| Variável                                                 | Usada para                                                   |
| -------------------------------------------------------- | ------------------------------------------------------------ |
| `GROQ_API_KEY`, `GROQ_MODEL`                             | Cérebro principal e transcrição de voz (necessário para voz) |
| `GEMINI_API_KEY`, `NVIDIA_API_KEY`, `OPENROUTER_API_KEY` | Cérebros de fallback; OpenRouter também fornece a voz        |
| `TAVILY_API_KEY`                                         | Busca na web                                                 |
| `DARLING_TTS`                                            | `cloud` (padrão), `system` (spd-say) ou `off`                |

Seu nome, voz e alternâncias são salvos em `~/.config/darling/prefs.json`. A senha nunca é salva lá nem em qualquer outro lugar.

Os modelos da palavra de ativação estão em `assets/` (`melspectrogram.onnx`, `embedding_model.onnx`, `hey_darling.onnx` + `.data`) e são incluídos nas builds de lançamento.

## Execução

```bash
npm install
npm run dev        # desenvolvimento, com recarregamento a quente do HUD
npm run build      # .deb de lançamento em target/release/bundle/deb/
npm test           # testes unitários Rust + verificação de tipos TypeScript
cargo run -p jarvis-core --example smoke -- "what's my battery?"   # cérebro + ferramentas, sem UI
```

`.cargo/config.toml` compila dependências C com `gcc-13`. O GCC 15 desta máquina emite assembly que o binutils 2.42 do Ubuntu 24.04 não consegue ler.

## Teclas

| Tecla            | Ação                                           |
| ---------------- | ---------------------------------------------- |
| "Hey Darling"    | Falar, com as mãos livres                      |
| Ctrl+Alt+Espaço  | Falar (pressione de novo para parar antes)     |
| Ctrl+Alt+D       | Mostrar ou ocultar o Darling                   |
| Enter / enviar   | Enviar a mensagem digitada                     |
| `/`              | Focar a barra de comandos                      |
| Esc              | Parar de falar ou cancelar a solicitação atual |
| ↑ / ↓            | Comandos anteriores                            |
| Ctrl+Enter / Esc | Aprovar / negar uma autorização                |

Fechar a janela a esconde na bandeja. Saia pelo menu da bandeja.

## Estrutura

```
crates/jarvis-core   cérebro, ferramentas, segurança, sudo, voz, palavra de ativação, captura de tela — sem UI, totalmente testável
src-tauri            janela, bandeja, atalhos, loop de ativação, ponte IPC
ui                   HUD (TypeScript, reator em canvas, movimento de molas — sem framework)
assets               logotipo (SVG + ícones exportados), modelos da palavra de ativação
scripts/             incrementador de versão usado pelo hook de commit (+ testes)
.githooks/           hooks do git versionados (ative com scripts/setup-hooks.sh)
```

## Desenvolvimento

```bash
./scripts/setup-hooks.sh   # uma vez: cada commit incrementa a VERSION (veja abaixo)
npm run ui:dev             # somente o HUD no navegador (backend simulado, porta 1420)
```

Verificações que devem continuar verdes: `npm test`, `cargo fmt --check` e
`python3 scripts/version_bump.py --check` (todas as versões espelhadas em sincronia).
O arquivo `CLAUDE.md` é o acordo de trabalho completo para agentes e humanos —
arquitetura, modelo de segurança e regras de commit incluídos.

## Versionamento e lançamentos

`VERSION` na raiz do repositório é a única fonte da verdade, e **cada commit
a incrementa em um passo** automaticamente (hook pre-commit -> `scripts/version_bump.py`,
espelhado nas configurações do Cargo, npm e Tauri):

- o patch carrega aos 9: `0.0.9 -> 0.1.0`
- o minor carrega aos 99: `0.99.9 -> 1.0.0`
- assim, o commit 1 é `v0.0.1` e o commit 10 é `v0.1.0`

Tags são criadas manualmente em marcos; enviar uma tag `v*.*.*` executa o workflow
Release, que compila o `.deb` e publica um lançamento no GitHub. Regras completas:
[`CLAUDE.md`](CLAUDE.md#versioning-the-rules--follow-exactly).

## Contribuição

Veja [`CONTRIBUTING.md`](CONTRIBUTING.md) para configuração, a convenção de commits granulares
e a lista de verificação de PR. Relatos de segurança: [`SECURITY.md`](SECURITY.md).

## Licença

MIT — veja [`LICENSE`](LICENSE).
