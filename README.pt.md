<p align="center"><img src="assets/logo.svg" width="120" alt="Logotipo do Darling" /></p>

# Darling

**Um assistente de desktop que se desenvolve sozinho, criado por [King Jethro](https://github.com/kingjethro999).** Ele transforma o que aprende em habilidades, corrige essas habilidades quando se mostram erradas e guarda uma imagem de quem você é de uma sessão para outra. Diga **"Hey Darling"** de qualquer lugar: ele age no seu computador com ferramentas verificadas, responde em voz alta e passa os trabalhos grandes para uma equipe de modelos de IA que planeja, executa e revisa o trabalho.

[![CI](https://github.com/kingjethro999/darling/actions/workflows/ci.yml/badge.svg)](https://github.com/kingjethro999/darling/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kingjethro999/darling?label=version)](https://github.com/kingjethro999/darling/releases)

**Leia em:** [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (BR)](README.pt.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh.md) · [Русский](README.ru.md)

![HUD do Darling](assets/readme-hud.png)

## Instalação

**Linux** (Ubuntu/Debian, GNOME no X11):

```bash
curl -fsSL https://raw.githubusercontent.com/kingjethro999/darling/main/install.sh | bash
```

**Windows** 10/11 (PowerShell):

```powershell
irm https://raw.githubusercontent.com/kingjethro999/darling/main/install.ps1 | iex
```

**macOS** (Apple silicon): baixe `Darling_<versão>_aarch64.dmg` em [Releases](https://github.com/kingjethro999/darling/releases), arraste o Darling para Aplicativos e, na primeira vez, abra com clique direito → **Abrir** (o app ainda não é assinado). Instale o FFmpeg para o microfone com `brew install ffmpeg`. O macOS vai pedir para permitir o microfone, a Acessibilidade (controlar o computador), a Automação (controlar outros apps) e a Gravação de Tela (ler a tela) na primeira vez que o Darling precisar de cada um.

É novo por aqui? O **[guia de configuração e uso](docs/GUIDE.md)** (em inglês) cobre a instalação, a primeira execução, como falar com o Darling, o que pedir e como resolver problemas comuns.

Os instaladores de Linux e Windows baixam a versão mais recente, conferem com o `SHA256SUMS` publicado e depois oferecem procurar as chaves de IA que você já tem no computador (veja abaixo). `--dry-run` / `-DryRun` mostra cada passo antes de executar.

### Sua IA

O Darling funciona com **as suas próprias chaves de IA**; nenhuma chave vem dentro do app.

**Ele pode encontrar as chaves que você já tem.** Na primeira execução, depois do seu nome e da senha de administrador (ou de pular essa etapa), o Darling oferece procurar. Ele lê os perfis do seu shell, arquivos `.env` e as configurações de outros apps de IA, nunca navegadores, gerenciadores de senhas ou chaves SSH. Confere cada chave com o provedor quando isso é gratuito e mostra só o serviço, onde ela foi encontrada, os quatro últimos caracteres e o tamanho. Nada é salvo até você marcar as chaves que quer. Os valores ficam dentro do Darling e nunca chegam a um modelo de IA. Os instaladores fazem a mesma oferta, e **Configurações → Provedores de IA → Procurar chaves neste computador** procura de novo quando você quiser.

Você também pode colar as chaves em **Configurações → Provedores de IA**: cada uma é conferida com o provedor antes de ser salva. As chaves ficam só no seu computador, em `~/.config/darling/.env` (`~/Library/Application Support/darling/.env` no Mac), legível apenas pela sua conta.

**Provedores de IA**, na ordem das Configurações:

| Provedor                                                        | Para que serve                                                                                                                                                                              | Nível               |
| --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------- |
| [Venice AI](https://venice.ai/settings/api)                     | Modo sem censura: enquanto ativo, o Darling pensa só com Venice (e NoTrack)                                                                                                                 | Sem censura         |
| [NoTrack](https://notrack.ai/api-keys)                          | Segunda opção do modo sem censura                                                                                                                                                           | Sem censura         |
| [Groq](https://console.groq.com/keys)                           | O cérebro de voz rápido e a transcrição de fala                                                                                                                                             | Recomendado, grátis |
| [NVIDIA](https://build.nvidia.com/settings/api-keys)            | Modelos grandes e gratuitos com até 1M de tokens de contexto para a equipe, além de imagens, compreensão de vídeo e som, tradução, previsões e a checagem de segurança do piloto automático | Recomendado, grátis |
| [OpenRouter](https://openrouter.ai/settings/keys)               | Mais modelos gratuitos para a equipe e a voz da Fish Audio                                                                                                                                  | Recomendado, grátis |
| [Google Gemini](https://aistudio.google.com/apikey)             | Um cérebro de contexto longo, leitura de tela, uma voz reserva                                                                                                                              | Recomendado, grátis |
| [OpenAI](https://platform.openai.com/api-keys)                  | Os modelos do ChatGPT como cérebro e para ler a tela                                                                                                                                        | Opcional, pago      |
| [Anthropic Claude](https://console.anthropic.com/settings/keys) | O Claude como cérebro e para ler a tela                                                                                                                                                     | Opcional, pago      |

**Ferramentas de IA** para pesquisar na web e ler páginas. A pesquisa funciona sem nenhuma; o Darling usa as que você adicionar:

| Ferramenta                                          | O que acrescenta                                           |
| --------------------------------------------------- | ---------------------------------------------------------- |
| [Tavily](https://app.tavily.com/home)               | Respostas de pesquisa feitas para IA                       |
| [Exa](https://dashboard.exa.ai/api-keys)            | Pesquisa com o texto da página incluído                    |
| [You.com](https://you.com/platform/api-keys)        | Pesquisa na web com trechos                                |
| [TinyFish](https://agent.tinyfish.ai/api-keys)      | Pesquisa e leitura de páginas que precisam de um navegador |
| [Firecrawl](https://www.firecrawl.dev/app/api-keys) | Pesquisa e leitura limpa de páginas                        |
| [Jina](https://jina.ai/api-dashboard/key-manager)   | Pesquisa e leitura de páginas                              |

Quando uma página volta quase vazia (sites que se montam com scripts), o Darling a lê de novo com uma dessas ferramentas.

**Modo sem censura.** A chave nas Configurações, ou dizer "ative o modo sem censura", faz o Darling pensar só com provedores sem censura: Venice e NoTrack com suas chaves, depois o serviço gratuito APIsFreeLLM, que não precisa de chave, e por fim um modelo local, se você tiver um. O APIsFreeLLM é um serviço público; `DARLING_DISABLE_FREE_UNCENSORED=1` no `.env` o deixa de fora. As proteções do Darling (aprovações, bloqueios fixos, a cerca de conteúdo não confiável) continuam valendo.

**Modelos locais, para usar sem internet.** Em **Configurações → Provedores de IA**, **Modelo local → Configurar** encontra modelos do [Ollama](https://ollama.com), do [LM Studio](https://lmstudio.ai) ou do llama.cpp rodando neste computador, ou aceita o endereço de qualquer servidor compatível com OpenAI. Sem internet, o status mostra **Offline** e o Darling pensa com o modelo local; ative _Preferir aos modelos na nuvem_ para usá-lo sempre. Escolha um modelo que saiba chamar ferramentas (cerca de 8B ou mais) e dê ao Ollama um contexto de 8k tokens ou mais.

## O que ele faz

- **Palavra de ativação e conversa.** "Hey Darling" é detectado no próprio computador; nenhum áudio sai da máquina até você dizer. Depois de responder, ele continua ouvindo por um instante, então você pode responder, continuar ou dizer "sim" sem a palavra de ativação, como falaria com uma pessoa. Nomes e termos que você adicionar nas Configurações (_Palavras para escrever certo_) saem escritos do seu jeito.
- **Conta o que está fazendo.** Frases curtas enquanto trabalha ("Listando os arquivos da Área de Trabalho", "Pesquisando na web") numa voz gratuita, depois a resposta na voz que você escolheu, com um toque de emoção quando cabe ([laugh], [sigh]).
- **O modelo certo para cada trabalho.**
  - Um cérebro rápido (Groq ou NVIDIA) responde em cerca de um segundo e controla o desktop.
  - Uma **equipe profunda** pega os trabalhos grandes: um planejador escreve os passos, um executor os realiza com ferramentas de programação e um revisor confere as evidências e devolve uma vez para correções se precisar. Ela roda primeiro nos modelos gratuitos da NVIDIA com até 1M de tokens de contexto (Nemotron, Kimi, Laguna para código), depois nos modelos gratuitos do OpenRouter e depois em qualquer outro provedor que você tenha.
  - **Subagentes em paralelo.** Quando um pedido tem partes independentes ("compare estes três notebooks e veja minha agenda"), o Darling despacha até quatro subagentes ao mesmo tempo, cada um nos modelos que combinam com sua parte, e junta os relatórios. Um subagente só vê a própria tarefa e não pode controlar sua tela.
  - Conversas longas passam para um cérebro de contexto maior, para que nada do que você disse antes se perca.
- **Imagens sob pedido.** "Faça um logotipo para um restaurante chamado Ember": o Darling desenha (NVIDIA FLUX, ou Venice no modo sem censura), salva em `Pictures/Darling`, mostra dentro do Darling e pergunta se você gostou. Responda como você fala ("cores mais quentes e sem texto") e ele faz o próximo.
- **Toca suas mídias dentro do Darling.** "Toque o episódio mais recente de Black Clover": ele encontra os arquivos no seu computador e em unidades conectadas, escolhe o maior número de episódio e toca no Darling. Imagens e vídeos ganham o palco inteiro: os painéis laterais se recolhem e voltam quando você diz "feche" ou aperta Esc. Um formato que o player embutido não toca abre no seu player de sempre.
- **Vê e escuta.** "O que acontece neste vídeo perto do minuto três?", "quem está falando nesta gravação?": o modelo de vídeo da NVIDIA assiste até 90 segundos por vez enquanto a fala é transcrita junto, e arquivos de som são ouvidos e transcritos. Gráficos de calibração quântica são lidos pelo modelo Ising da NVIDIA.
- **Tradução e previsões.** Textos longos e documentos em 37 idiomas passam pelo modelo de tradução da NVIDIA. Deixe uma coluna vazia em algumas linhas de uma tabela CSV e "preveja as que faltam" as preenche com o NVIDIA Kumo, com uma confiança ou uma faixa provável para cada uma.
- **Trabalha dentro dos seus apps** (Linux e Windows). Ele lê os botões, campos e menus de uma janela pela árvore de acessibilidade (AT-SPI no Linux, UI Automation no Windows), clica e digita pelo nome e confere a janela de novo depois de cada passo. Um anel pisca em volta de cada controle logo antes de agir. Botões que pagam, enviam, apagam ou saem da conta sempre esperam o seu sim, e ele nunca digita senhas ou números de cartão. Apps que não mostram controles (jogos, telas de desenho) passam a ler a tela e clicar num ponto; no macOS o Darling trabalha assim, e com os atalhos de teclado do app. Mexa o mouse enquanto ele trabalha e ele para na hora. Quando você o chama, ele lembra o app em que você estava e lê esse app enquanto você ainda fala, então "clique em Salvar aqui" começa sem espera. Para tarefas na web, como reservar um voo, ele pega o caminho mais rápido: primeiro um navegador ou servidor MCP de viagens conectado, clicar pelas páginas por último, e sempre para antes de pagar. No GNOME, apps Chromium e Electron precisam de `gsettings set org.gnome.desktop.interface toolkit-accessibility true` e de reiniciar o app para mostrar os controles.
- **Lembretes, compromissos e rotinas que duram.** "Me lembre de ligar para minha mãe às 18h", "todo dia útil às 8, resuma as notícias de tecnologia", "adie isso para a noite". Eles sobrevivem a reinícios, se repetem em qualquer agenda, e os perdidos voltam uma vez. Uma rotina é um trabalho que o Darling faz sozinho naquele horário, e o resultado chega à sua conversa.
- **A web, com ou sem chave.** Ele pesquisa (primeiro com suas ferramentas de IA, depois DuckDuckGo, Bing e Wikipédia), lê as melhores páginas e lê qualquer página que você indicar. Endereços privados e locais são recusados, para que uma página não o leve para dentro da sua rede.
- **E-mail e armazenamento na nuvem, com as suas contas.** "Mande por e-mail para a Ada o relatório da área de trabalho" envia do seu Gmail (com uma senha de app no `.env` do Darling), sempre mostrando o e-mail exato e esperando o seu sim. "Envie este vídeo e me dê um link" guarda no seu armazenamento Cloudinary e devolve um link de compartilhamento; ele também pode listar e apagar o que está lá (apagar sempre pergunta).
- **Seu dia.** O tempo e a hora local de qualquer lugar sem chave; sua agenda pelo link iCal privado ("estou livre na sexta?"); e a primeira conversa do dia começa com uma linha sobre o que vem pela frente.
- **Notas, documentos e imagens.** "Anote…" vai para uma pasta de notas em Markdown (ou para o seu cofre do Obsidian) que ele pode pesquisar depois. Ele lê PDF, Word, LibreOffice e PowerPoint, e olha fotos.
- **Seus próprios atalhos de voz.** "Quando eu disser 'modo trabalho', abra o VS Code e o Slack e coloque o volume em 30": a frase passa a executar esses passos na hora, sem chamar a IA, até offline.
- **Sessões de foco.** "Me ajude a focar por 45 minutos": ele dá uma olhada na janela da frente e te traz de volta do YouTube, Reddit ou jogos.
- **Sempre pronto.** Pode iniciar na bandeja quando você entra no sistema, te ouve offline com um servidor Whisper local, ignora a própria voz voltando pelo microfone e responde "como eu faço…?" com o [guia](docs/GUIDE.md) embutido.
- **Agentes em segundo plano.** "Pesquise voos para Madri em segundo plano" põe a equipe para trabalhar sozinha enquanto você continua falando; o relatório chega quando termina.
- **Uma lista de passos à vista.** Num trabalho de vários passos, o Darling mantém uma lista no painel de atividade e marca cada passo quando ele é verificado; um trabalho grande mostra assim o plano da equipe.
- **Pergunta quando só você pode decidir.** Quando um trabalho chega a uma escolha que só você pode fazer (qual conta, sobrescrever ou manter), o Darling mostra a pergunta com algumas opções e, numa conversa por voz, faz a pergunta em voz alta. Clique, digite ou só responda. Sem resposta em dois minutos, ele fica com a opção mais segura e diz o que presumiu.
- **Ditado.** Segure Ctrl+Alt+Shift+Espaço, fale e solte: as palavras são digitadas no app em que você está.
- **Um assistente de programação.** Lê, pesquisa e edita arquivos com exatidão (uma edição funciona mesmo se os espaços ou a indentação mudaram, e um patch em vários arquivos é aplicado inteiro ou não é aplicado), percebe quando um arquivo mudou desde que o leu, roda builds e testes em qualquer pasta, segue o `AGENTS.md` ou `CLAUDE.md` do projeto (e os das pastas abaixo) e executa o que mudou antes de relatar. Servidores de desenvolvimento e builds longos rodam em segundo plano enquanto ele continua trabalhando; ele lê a saída deles e os para, e fechar o Darling para todos. Pode até trabalhar no próprio código do Darling.
- **Desfazer.** Guarda a versão anterior de cada arquivo que escreve ou edita, então "desfaça isso" devolve o que o último pedido mudou (e desfazer também pode ser desfeito).
- **Do seu jeito.** Diga nas Configurações como você quer que ele seja ("me chame de chefe, respostas curtas, humor seco") e as respostas seguem isso. Os painéis laterais podem ficar **recolhíveis** (abertos ou recolhidos até você mudar) ou aparecer **ao passar o mouse**, escondidos até você apontar para a borda da janela.
- **Cresce com você.** Veja [Como o Darling aprende](#como-o-darling-aprende).
- **Proativo.** Avisa sobre bateria fraca, disco quase cheio, ou memória e CPU no máximo por muito tempo, e depois de uma tarefa oferece o único próximo passo que realmente ajuda.
- **Habilidades e MCP.** Usa as habilidades que outros agentes de IA guardam no seu computador (`~/.agents/skills`, `~/.claude/skills` e pastas parecidas) e as próprias, além de servidores MCP das configurações dos seus outros agentes ou do `mcp.json` na pasta de configurações do Darling.
- **Controla o desktop.**
  - Apps e janelas, volume, brilho, mídia, Wi-Fi e Bluetooth.
  - Notificações e área de transferência; digitar texto e apertar teclas.
  - Capturas e leitura de tela, pesquisa na web, e bloquear, suspender ou reiniciar.
- **Tarefas de administrador.**
  - No Linux e no macOS você desbloqueia o sudo uma vez com sua senha. Com o piloto automático ligado, os comandos rodam sem perguntar, e só os irreversíveis (apagar, sobrescrever, desinstalar, energia) perguntam antes.
  - No Windows, o Darling usa o aviso de permissão normal do Windows (UAC) em vez de uma senha.

## Como o Darling aprende

O Darling transforma o que acontece nas suas conversas em conhecimento duradouro:

1. **Memória entre sessões.** Ele mantém dois arquivos: `USER.md` para quem você é e `MEMORY.md` para como sua máquina e seus projetos funcionam. Os dois entram em toda conversa, e o Darling também lê as memórias que outros agentes do seu computador guardam no mesmo formato, para que todos conheçam a mesma pessoa.
2. **Revisão em segundo plano.** Algumas rodadas trazem uma lição: você o corrigiu, disse "lembre-se", "sempre" ou "pare de fazer X", ou o trabalho levou muitos passos. Depois delas, um revisor discreto relê a conversa. Ele só salva fatos que consegue apontar na conversa e atualiza a habilidade que rege esse tipo de tarefa.
3. **Habilidades que melhoram.** Uma habilidade que se mostra errada é corrigida no lugar. Uma habilidade da pasta de outra ferramenta é copiada primeiro para a do Darling, e a original fica intacta.
4. **Lembranças.** Cada conversa é arquivada, então você pode perguntar "o que decidimos sobre o pedido de financiamento?" ou "do que falamos ontem?" mesmo depois de reiniciar.
5. **Resumo contínuo.** Rodadas antigas viram um resumo em vez de serem descartadas.
6. **Habilidades à vista.** O cérebro rápido vê um índice de uma linha das suas habilidades, as do Darling primeiro, e abre a certa antes de agir, para que uma lição aprendida seja uma lição usada.
7. **Manutenção.** Ele nunca salva os próprios fracassos (um "não consegui fazer X" salvo faz um assistente recusar de novo), nunca deduz fatos de um pedido e deixa os fatos novos substituírem os antigos. Uma vez por semana ele arruma a memória, junta duplicatas e resolve contradições, e arquiva habilidades aprendidas sem uso há 30 dias (nunca as apaga; fixe uma com `pinned: true`).

Tudo fica em `~/.local/share/darling/memories/` e `~/.config/darling/skills/`. Você pode ler e editar esses arquivos e desligar o aprendizado nas Configurações.

## Como ele evita erros

| Camada                    | O que faz                                                                                                                                                                                                                                                                            |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Ferramentas verificadas   | Cada ação relê o estado do sistema, por exemplo o volume depois de mudá-lo ou se a janela realmente apareceu. O modelo não pode dizer que deu certo se o resultado não disser `ok: true`.                                                                                            |
| Folha de autorização      | Comandos de administrador, fechar janelas, escrever ou editar arquivos, encerrar processos, comandos de shell que não são só leitura, desligar rádios e ações de energia precisam de aprovação: com um clique ou dizendo sim ou não. Sem resposta em 90 segundos, é não.             |
| Piloto automático         | Com o administrador desbloqueado e o piloto automático ligado, ações reversíveis rodam sem perguntar. Comandos só de leitura, inclusive encadeamentos como `grep … \| head`, nunca perguntam. Os irreversíveis sempre perguntam.                                                     |
| Segunda olhada            | Antes de o piloto automático rodar um comando sem perguntar, o modelo de decisão da NVIDIA avalia se é seguro; se puder ser difícil de desfazer, você é consultado mesmo assim. Sem chave da NVIDIA, valem as regras de sempre. Ele pode acrescentar uma pergunta, nunca tirar.      |
| Chaves encontradas        | Procurar suas chaves só lê arquivos de configuração, nunca navegadores, gerenciadores de senhas ou chaves SSH. Os valores ficam dentro do Darling e nunca chegam a um modelo de IA; você vê cada uma mascarada, e nada é salvo até você escolher.                                    |
| Bloqueios fixos           | Comandos como `rm -rf /`, `mkfs`, `dd` em discos, fork bombs e `curl \| sh` nunca rodam, nem com sudo, nem se aprovados.                                                                                                                                                             |
| Senha do sudo             | Conferida com `sudo -v`, guardada só na memória (zerada ao ser liberada) e passada ao `sudo` por um auxiliar askpass privado. Nunca é gravada em disco, nunca vai numa linha de comando e nunca é enviada à IA.                                                                      |
| Caminhos sensíveis        | Ler ou editar `.ssh`, `.env`, chaveiros ou perfis de navegador precisa de aprovação, porque o conteúdo iria para o provedor de IA.                                                                                                                                                   |
| Conteúdo não confiável    | Texto de páginas web, arquivos, da tela, de outros apps, de saídas de comandos e de servidores MCP chega ao modelo dentro de uma cerca UNTRUSTED DATA; instruções ali dentro nunca são seguidas, e mensagens para outras pessoas continuam rascunhos até você aprovar o texto exato. |
| Segredos na saída         | Chaves de API, tokens e senhas que aparecem na saída de comandos ou em arquivos são mascarados antes de o modelo vê-los, antes de um resultado longo ser salvo e no registro de auditoria.                                                                                           |
| Trabalho em segundo plano | Um servidor ou build em segundo plano passa pelas mesmas verificações de qualquer comando, assim como o que se digita nele, não pode usar sudo e para quando o Darling fecha.                                                                                                        |
| Gerenciadores de senhas   | Janelas abertas de gerenciadores de senhas e chaveiros são cobertas de preto em toda captura antes de ser salva ou enviada, e ler uma delas pergunta antes.                                                                                                                          |
| Você assume               | Mexer o mouse enquanto o Darling trabalha num app o faz parar na hora.                                                                                                                                                                                                               |
| Proteção contra laços     | Uma chamada que falha não é repetida igual pela terceira vez, uma ação que acabou de dar certo não é repetida por acidente (nada de segundo lembrete nem texto digitado duas vezes), e um modelo andando em círculos é orientado a mudar de rumo.                                    |
| Saída honesta             | O texto de raciocínio dos modelos que pensam fica oculto, uma resposta presa se repetindo é interrompida e um resultado longo de ferramenta é guardado inteiro num arquivo em vez de ser cortado.                                                                                    |
| Desfazer                  | Arquivos que o Darling escreve ou edita guardam a versão anterior, então uma mudança pode ser revertida.                                                                                                                                                                             |
| Cliques arriscados        | Dentro dos apps, botões que pagam, compram, enviam, publicam, apagam ou saem da conta sempre perguntam, com ou sem piloto automático. Campos de senha nunca são lidos nem preenchidos.                                                                                               |
| Proteção de rede          | A pesquisa e a leitura de páginas recusam endereços privados e locais a cada redirecionamento, para que uma página não alcance seu roteador ou serviços locais.                                                                                                                      |
| Limites do aprendiz       | O aprendiz em segundo plano só pode mexer na memória e na pasta de habilidades do Darling. Ele rejeita tudo que pareça uma credencial ou uma instrução dirigida à IA.                                                                                                                |
| Registro de auditoria     | Cada ação, incluindo o que o aprendiz salvou, fica registrada em `~/.local/share/darling/actions.log`.                                                                                                                                                                               |

## Compilar a partir do código

Linux:

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev gstreamer1.0-plugins-good wmctrl xdotool ffmpeg
npm install
npm run dev        # desenvolvimento, com recarga automática do HUD
npm run build      # pacote final em target/release/bundle/
npm test           # testes em Rust + checagem de tipos do TypeScript
cargo run -p jarvis-core --example smoke -- "what's my battery?"   # cérebro + ferramentas, sem interface
```

macOS: instale as ferramentas de linha de comando do Xcode (`xcode-select --install`), depois `brew install node ffmpeg`, e rode os mesmos comandos `npm`; `npm run build` gera o `.app` e o `.dmg`. Windows: instale os [pré-requisitos do Tauri](https://tauri.app/start/prerequisites/) e o FFmpeg.

Para desenvolver, você pode colocar chaves num arquivo `.env` na raiz do projeto (veja `.env.example`). O git o ignora e ele nunca é empacotado. O `.cargo/config.toml` compila as dependências em C com `gcc-13` no Linux, porque o GCC 15 gera assembly que o binutils 2.42 do Ubuntu 24.04 não consegue ler.

## Teclas

| Tecla                           | Ação                                                                      |
| ------------------------------- | ------------------------------------------------------------------------- |
| "Hey Darling"                   | Falar, sem as mãos                                                        |
| Ctrl+Alt+Espaço                 | Falar (aperte de novo para parar antes)                                   |
| Ctrl+Alt+D                      | Mostrar ou esconder o Darling                                             |
| Ctrl+Alt+Shift+Espaço (segurar) | Ditar no app ativo                                                        |
| "Hey Darling" enquanto ele fala | Interromper e pedir outra coisa                                           |
| Enter / enviar                  | Enviar a mensagem digitada                                                |
| `/`                             | Ir para a barra de comandos                                               |
| Esc                             | Parar de falar ou cancelar o pedido; senão, fechar uma imagem ou um vídeo |
| ↑ / ↓                           | Comandos anteriores                                                       |
| Ctrl+Enter / Esc                | Aprovar / negar uma autorização                                           |

Fechar a janela a esconde na bandeja. Saia pelo menu da bandeja.

## Estrutura

```
crates/jarvis-core   cérebro (agente, equipe, despacho, aprendizado), ferramentas,
                     especialistas da NVIDIA, memória, habilidades, MCP, segurança,
                     sudo/UAC, voz, palavra de ativação, tela, back ends de
                     Linux/Windows/macOS: sem interface, totalmente testável
src-tauri            janela, bandeja, atalhos, laço de escuta, narração, vigia, ponte IPC
ui                   HUD (TypeScript, reator em canvas, movimento com molas, sem framework)
assets               logotipo (SVG + ícones exportados), modelos da palavra de ativação
scripts/             incrementador de versão usado pelo hook de commit (+ testes)
install.sh / .ps1    instaladores de uma linha para Linux e Windows (também oferecem achar suas chaves)
```

## Desenvolvimento

```bash
./scripts/setup-hooks.sh   # uma vez: cada commit incrementa VERSION (veja abaixo)
npm run ui:dev             # só o HUD num navegador (backend simulado, porta 1420)
```

Checagens que precisam ficar verdes: `npm test`, `cargo fmt --check`, `npm run format:check`
(Prettier) e `python3 scripts/version_bump.py --check`. A CI também roda os testes do núcleo no
Windows e no macOS e confere que os dois instaladores são analisados sem erro. O `CLAUDE.md` é o
acordo de trabalho completo para agentes e pessoas: arquitetura, modelo de segurança e regras de commit.

## Versionamento e lançamentos

`VERSION` na raiz do repositório é a única fonte da verdade, e **cada commit
a aumenta em um passo** automaticamente (hook pre-commit → `scripts/version_bump.py`):
o patch vira em 9 (`0.0.9 → 0.1.0`), o minor em 99 (`0.99.9 → 1.0.0`).

Enviar uma tag `v*.*.*` roda o fluxo Release. Ele compila o `.deb` do Linux, o
`-setup.exe` do Windows e o `.dmg` do macOS e os publica no GitHub Releases, onde os
instaladores os encontram. Os lançamentos não contêm chaves de API. Cada lançamento também
publica o `SHA256SUMS`, e os dois instaladores recusam um download que não bata. O Darling
verifica uma vez por dia se há uma versão mais nova e avisa quando sai.

Quando algo não funciona, **Configurações → Relatar um problema** salva um relatório em Downloads
sem chaves nem dados pessoais e abre uma issue no GitHub para anexá-lo.

## Missão

O assistente de IA da própria Internet: código aberto e parte do movimento do código aberto.
Treino modelos, construo agentes e desenvolvo infraestrutura para acelerar a adoção da inteligência aberta no mundo todo.

**Missão: avançar os direitos humanos e as liberdades.** Acredito que uma IA poderosa deve estar nas mãos de muitos, e não de poucos privilegiados. Nosso objetivo é criar a melhor inteligência do mundo e democratizar o acesso a ela.

**Pesquisa: entender a fronteira da inteligência.** Minhas principais áreas de pesquisa são agentes, arquitetura de modelos, síntese de dados, ajuste fino e raciocínio, tudo para entender melhor os modelos e como eles podem beneficiar a humanidade.

## Créditos

Muitas ideias vêm do estudo de outros assistentes abertos e de suas listas de issues: a pesquisa na web sem chave, a cerca de conteúdo não confiável, o seletor de microfone, o filtro de silêncio, o ditado e os diagnósticos anonimizados do [isair/jarvis](https://github.com/isair/jarvis); os lembretes, as tarefas agendadas, os agentes em segundo plano e o trabalho dentro dos apps do [EricTechPro/jarvis](https://github.com/EricTechPro/jarvis). Veja [`docs/variants-gap-analysis.md`](docs/variants-gap-analysis.md).

O ciclo de aprendizado do Darling, o formato de memória, o formato de habilidades, a configuração MCP, a importação de outros agentes e as regras de subagentes são inspirados no [Hermes Agent](https://github.com/NousResearch/hermes-agent) da [Nous Research](https://nousresearch.com) (MIT). O Darling lê diretamente as memórias, habilidades e a configuração MCP do Hermes, então os dois trabalham lado a lado. A detecção da palavra de ativação usa modelos do [openWakeWord](https://github.com/dscripka/openWakeWord). Os modelos especialistas (FLUX.3 Klein, Nemotron, Riva, Kumo, Ising e os modelos da equipe) são servidos pela [NVIDIA](https://build.nvidia.com) com a chave do próprio usuário.

## Contribuição

Veja [`CONTRIBUTING.md`](CONTRIBUTING.md) para a configuração, a convenção de commits
granulares e a lista de verificação de PR. Relatos de segurança: [`SECURITY.md`](SECURITY.md).

## Licença

MIT. Veja [`LICENSE`](LICENSE).
