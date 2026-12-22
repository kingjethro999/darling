<p align="center"><img src="assets/logo.svg" width="120" alt="Darling 标志" /></p>

# Darling

**一个会自我成长的桌面助手，由 [King Jethro](https://github.com/kingjethro999) 打造。** 它把学到的东西变成技能，在技能出错时修正它们，并在一次次会话之间记住你是谁。在任何地方说 **"Hey Darling"**，它就会用经过验证的工具在你的电脑上动手，大声回答你，并把大任务交给一组 AI 模型去规划、执行和复查。

[![CI](https://github.com/kingjethro999/darling/actions/workflows/ci.yml/badge.svg)](https://github.com/kingjethro999/darling/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kingjethro999/darling?label=version)](https://github.com/kingjethro999/darling/releases)

**阅读语言：** [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (BR)](README.pt.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh.md) · [Русский](README.ru.md)

![Darling HUD](assets/readme-hud.png)

## 安装

**Linux**（Ubuntu/Debian，X11 上的 GNOME）：

```bash
curl -fsSL https://raw.githubusercontent.com/kingjethro999/darling/main/install.sh | bash
```

**Windows** 10/11（PowerShell）：

```powershell
irm https://raw.githubusercontent.com/kingjethro999/darling/main/install.ps1 | iex
```

**macOS**（Apple 芯片）：从 [Releases](https://github.com/kingjethro999/darling/releases) 下载 `Darling_<版本>_aarch64.dmg`，把 Darling 拖进“应用程序”，第一次请右键 → **打开**（应用尚未签名）。用 `brew install ffmpeg` 安装 FFmpeg 以使用麦克风。Darling 第一次需要时，macOS 会请你允许麦克风、辅助功能（控制电脑）、自动化（控制其他应用）和屏幕录制（读取屏幕）。

第一次来？**[安装与使用指南](docs/GUIDE.md)**（英文）介绍了安装、首次运行、如何与 Darling 交谈、可以让它做什么，以及常见问题的解决方法。

Linux 和 Windows 安装程序会获取最新版本，用发布的 `SHA256SUMS` 校验，然后询问是否查找你电脑上已有的 AI 密钥（见下文）。`--dry-run` / `-DryRun` 会先展示每一步。

### 你的 AI

Darling 使用 **你自己的 AI 密钥**；应用里不带任何密钥。

**它能找到你已有的密钥。** 首次启动时，在填写名字和管理员密码（或跳过）之后，Darling 会提出帮你查找。它读取你的 shell 配置文件、`.env` 文件和其他 AI 应用的设置，从不读取浏览器、密码管理器或 SSH 密钥。在免费的情况下，它会向提供方验证每个密钥，并只显示服务名、所在位置、最后四个字符和长度。在你勾选想要的密钥之前，什么都不会保存。密钥的值只留在 Darling 内部，绝不会发给任何 AI 模型。安装程序也会提供同样的查找，**设置 → AI 提供方 → 在这台电脑上查找密钥** 可以随时再找一次。

你也可以在 **设置 → AI 提供方** 里自己粘贴密钥：每个密钥保存前都会向提供方验证。密钥只保存在你的电脑上，位于 `~/.config/darling/.env`（Mac 上为 `~/Library/Application Support/darling/.env`），只有你的账户能读取。

**AI 提供方**，按设置中的顺序：

| 提供方                                                          | 用途                                                                                                           | 级别       |
| --------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------- | ---------- |
| [Venice AI](https://venice.ai/settings/api)                     | 无审查模式：开启时 Darling 只用 Venice（和 NoTrack）思考                                                       | 无审查     |
| [NoTrack](https://notrack.ai/api-keys)                          | 无审查模式的第二选择                                                                                           | 无审查     |
| [Groq](https://console.groq.com/keys)                           | 快速的语音大脑和语音转文字                                                                                     | 推荐，免费 |
| [NVIDIA](https://build.nvidia.com/settings/api-keys)            | 供团队使用、上下文最长 1M token 的免费大模型，以及图片生成、视频和声音理解、翻译、预测和自动驾驶模式的安全检查 | 推荐，免费 |
| [OpenRouter](https://openrouter.ai/settings/keys)               | 更多免费团队模型和 Fish Audio 语音                                                                             | 推荐，免费 |
| [Google Gemini](https://aistudio.google.com/apikey)             | 长上下文大脑、读取屏幕、备用语音                                                                               | 推荐，免费 |
| [OpenAI](https://platform.openai.com/api-keys)                  | 以 ChatGPT 的模型作为大脑并读取屏幕                                                                            | 可选，付费 |
| [Anthropic Claude](https://console.anthropic.com/settings/keys) | 以 Claude 作为大脑并读取屏幕                                                                                   | 可选，付费 |

**AI 工具**，用于网页搜索和阅读网页。一个都没有也能搜索；Darling 会使用你添加的那些：

| 工具                                                | 带来什么                           |
| --------------------------------------------------- | ---------------------------------- |
| [Tavily](https://app.tavily.com/home)               | 为 AI 设计的搜索答案               |
| [Exa](https://dashboard.exa.ai/api-keys)            | 附带网页正文的搜索                 |
| [You.com](https://you.com/platform/api-keys)        | 带摘要片段的网页搜索               |
| [TinyFish](https://agent.tinyfish.ai/api-keys)      | 搜索，以及读取需要真实浏览器的网页 |
| [Firecrawl](https://www.firecrawl.dev/app/api-keys) | 搜索和干净的网页读取               |
| [Jina](https://jina.ai/api-dashboard/key-manager)   | 搜索和网页读取                     |

当一个网页几乎是空的（靠脚本生成内容的网站），Darling 会用其中一个工具再读一遍。

**无审查模式。** 设置里的开关，或者说"打开无审查模式"，会让 Darling 只用无审查的提供方思考：先是用你密钥的 Venice 和 NoTrack，然后是不需要密钥的免费服务 APIsFreeLLM，最后是你已有的本地模型。APIsFreeLLM 是公共服务；在 `.env` 里写 `DARLING_DISABLE_FREE_UNCENSORED=1` 即可不用它。Darling 自己的安全检查（审批、硬性拦截、不可信内容隔离）依然有效。

**本地模型，离线也能用。** 在 **设置 → AI 提供方** 中，**本地模型 → 设置** 会找到这台电脑上运行的 [Ollama](https://ollama.com)、[LM Studio](https://lmstudio.ai) 或 llama.cpp 模型，也可以填写任何兼容 OpenAI 的服务器地址。断网时状态显示 **离线**，Darling 改用本地模型思考；打开 _优先于云端模型_ 就会一直使用它。请选一个能调用工具的模型（大约 8B 或更大），并给 Ollama 8k token 或更多的上下文。

## 它能做什么

- **唤醒词与对话。** "Hey Darling" 在本机检测；在你说出它之前，没有任何声音离开电脑。回答之后它会再听一会儿，所以你可以直接回答、继续或说"好"，不用再说唤醒词，就像和人说话一样。 你在设置里添加的人名和术语（_要拼对的词_）会按你的写法写出来。
- **边做边说。** 工作时用免费语音说些简短的话（"正在列出桌面上的文件""正在上网查"），然后用你选的声音回答，合适时带一点情绪（[laugh]、[sigh]）。
- **每件事用对的模型。**
  - 快速大脑（Groq 或 NVIDIA）大约一秒内回答，并控制桌面。
  - **深度团队** 负责大任务：规划者写出步骤，执行者用编程工具完成，审查者检查证据，必要时退回修改一次。它先用 NVIDIA 上下文最长 1M token 的免费模型（Nemotron、Kimi、写代码用 Laguna），再用 OpenRouter 的免费模型，然后是你拥有的其他所有提供方。
  - **并行子代理。** 当请求包含互不相关的部分（"比较这三台笔记本，再看看我的日历"），Darling 会同时派出最多四个子代理，每个都用最适合自己那部分的模型，再把报告汇总。子代理只能看到自己的任务，不能操作你的屏幕。
  - 长对话会转到上下文更大的大脑，你之前说的话不会丢。
- **按需画图。** "给一家叫 Ember 的餐厅做个标志"：Darling 画出来（NVIDIA FLUX，无审查模式下用 Venice），保存到 `Pictures/Darling`，在 Darling 里展示，并问你喜不喜欢。像平常说话一样回答它（"颜色暖一点，不要文字"），它就画下一张。
- **在 Darling 里播放你的媒体。** "播放最新一集《黑色五叶草》"：它在你的电脑和外接硬盘上找到文件，挑出集数最大的一集，在 Darling 里播放。图片和视频占据整个舞台：两侧面板会收起，等你说"关掉它"或按 Esc 时再回来。内置播放器放不了的格式会用你平时的播放器打开。
- **能看也能听。** "这个视频第三分钟左右发生了什么？""这段录音里是谁在说话？"：NVIDIA 的视频模型一次最多看 90 秒，同时把语音转成文字；声音文件会被听并转写。量子校准图由 NVIDIA 的 Ising 模型读取。
- **翻译与预测。** 37 种语言的长文本和文档交给 NVIDIA 的翻译模型。在 CSV 表格里把某一列在部分行留空，说"预测缺的那些"，NVIDIA Kumo 就会填上，并给出每个值的置信度或可能范围。
- **在你的应用里操作**（Linux 和 Windows）。它通过无障碍树（Linux 上的 AT-SPI、Windows 上的 UI Automation）读取窗口的按钮、输入框和菜单，按名称点击和输入，每一步之后重新检查窗口。动手前，控件周围会闪一下光环。付款、发送、删除或退出登录的按钮一定等你同意，它也从不输入密码或卡号。没有可见控件的应用（游戏、画布）会改为读取屏幕并点击某个位置；在 macOS 上 Darling 就是这样工作的，再加上应用的键盘快捷键。它工作时你一动鼠标，它立刻停下。你呼叫它时，它会记住你所在的应用，并在你还在说话时就读取它，所以"在这里点保存"不用等。订机票这类网页任务，它走最快的路：先用连接好的浏览器或旅行 MCP 服务器，最后才逐页点击，并且总在付款前停下。GNOME 上的 Chromium 和 Electron 应用需要 `gsettings set org.gnome.desktop.interface toolkit-accessibility true` 并重启该应用，才会显示控件。
- **不会丢的提醒、承诺和例行任务。** "6 点提醒我给妈妈打电话""每个工作日 8 点总结科技新闻""把那个推迟到今晚"。重启后依然有效，可以按任何时间表重复，错过的会再提醒一次。例行任务是 Darling 到点自己完成的工作，结果会出现在你的对话里。
- **有没有密钥都能上网。** 它会搜索（先用你的 AI 工具，再用 DuckDuckGo、必应和维基百科），读最好的几个网页，也能读你指定的任何网页。私有和本地地址一律拒绝，网页无法把它引进你的内网。
- **用你自己的账户收发邮件和云存储。** "把桌面上的报告发邮件给 Ada" 会从你的 Gmail 发出（Darling 的 `.env` 中放一个应用专用密码），并且总会先给你看确切的邮件、等你同意。"上传这个视频，给我个链接" 会存进你的 Cloudinary 并给你分享链接；它也能列出和删除里面的内容（删除总会先问）。
- **你的一天。** 任何地方的天气和当地时间，无需密钥；通过私有 iCal 链接读取你的日历（"我周五有空吗？"）；每天第一次对话会用一句话告诉你今天有什么安排。
- **笔记、文档和图片。** "记一下……" 会写进 Markdown 笔记文件夹（或你的 Obsidian 库），之后可以搜索。它能读 PDF、Word、LibreOffice 和 PowerPoint 文件，也能看照片。
- **你自己的语音快捷指令。** "当我说'工作模式'时，打开 VS Code 和 Slack，把音量调到 30"：以后说出这句话就会立刻执行这些步骤，不调用 AI，离线也行。
- **专注时段。** "帮我专注 45 分钟"：它会看一眼最前面的窗口，把你从 YouTube、Reddit 或游戏拉回来。
- **随时待命。** 可以在登录时以托盘方式启动，通过本地 Whisper 服务器离线听你说话，忽略从麦克风传回来的自己的声音，并用内置[指南](docs/GUIDE.md)回答"怎么……？"。
- **后台代理。** "在后台查一下去马德里的航班" 会让团队独自开工，你可以继续聊；完成后报告会送回来。
- **看得见的清单。** 多步骤的任务，Darling 会在活动面板里列一张清单，每一步核实后就勾掉；大任务会这样显示团队的计划。
- **只有你能决定时，它会问你。** 任务遇到只有你能做的选择（用哪个账号、覆盖还是保留）时，Darling 会在屏幕上给出问题和几个选项，语音对话时还会说出来。点一下、打字或直接回答都行。两分钟内没有回答，它会选最稳妥的做法，并告诉你它做了什么假设。
- **听写。** 按住 Ctrl+Alt+Shift+空格，说话，松开：文字会输入到你当前所在的应用里。
- **编程助手。** 它精确地读取、搜索和编辑文件（空格或缩进有出入时编辑照样能落地，跨多个文件的补丁要么整体生效、要么完全不改），能发现文件在读取后被改动过，在任何文件夹里运行构建和测试，遵守项目自己的 `AGENTS.md` 或 `CLAUDE.md`（以及下层文件夹里的），并在汇报前运行它改过的东西。开发服务器和耗时的构建在后台运行，它可以继续工作，读取它们的输出并停止它们；退出 Darling 时它们会全部停止。它甚至能修改 Darling 自己的源码。
- **撤销。** 它会保留自己写入或编辑过的每个文件的旧版本，所以"撤销那个"会恢复上一次请求所做的改动（撤销本身也能撤销）。
- **按你的方式。** 在设置里告诉它你希望它是什么样（"叫我老大，回答简短，来点冷幽默"），它的回答就会照做。两侧面板可以是 **可折叠**（保持展开或收起，直到你改变）或 **悬停显示**，平时隐藏，指针移到窗口边缘时才出现。
- **与你一起成长。** 见 [Darling 如何学习](#darling-如何学习)。
- **主动提醒。** 电量低、磁盘快满、内存和 CPU 长时间满载时它会说出来；完成任务后，它只提一个真正有用的下一步。
- **技能与 MCP。** 它会使用电脑上其他 AI 代理保存的技能（`~/.agents/skills`、`~/.claude/skills` 等文件夹）和它自己的技能，以及来自你其他代理设置或 Darling 设置文件夹中 `mcp.json` 的 MCP 服务器。
- **控制桌面。**
  - 应用和窗口、音量、亮度、媒体、Wi-Fi 和蓝牙。
  - 通知和剪贴板；输入文字和按键。
  - 截图和读屏、网页搜索，以及锁屏、休眠或重启。
- **管理员任务。**
  - 在 Linux 和 macOS 上，你只需用密码解锁一次 sudo。打开自动驾驶后，命令就会直接执行，只有不可逆的操作（删除、覆盖、卸载、电源）会先问你。
  - 在 Windows 上，Darling 使用 Windows 常规的权限提示（UAC），不需要密码。

## Darling 如何学习

Darling 会把对话中发生的事变成长久的知识：

1. **跨会话记忆。** 它保存两份记录：`USER.md` 记你是谁，`MEMORY.md` 记你的电脑和项目如何运作。两份都会进入每次对话，Darling 还会读取电脑上其他代理用同样格式保存的记忆，所以它们认识的是同一个你。
2. **后台复盘。** 有些对话带着教训：你纠正了它，说了"记住""总是"或"别再做 X"，或者工作花了很多步骤。之后，一个安静的复盘者会重读这段对话。它只保存能在对话中找到依据的事实，并更新负责这类任务的技能。
3. **会进步的技能。** 发现有错的技能会被就地修正。来自其他工具文件夹的技能会先复制到 Darling 自己的文件夹，原件保持不动。
4. **回忆。** 每次交流都会归档，所以即使重启之后，你也可以问"关于那个资金申请我们是怎么决定的？"或"我们昨天聊了什么？"。
5. **滚动摘要。** 较早的对话会被压缩成摘要，而不是直接丢掉。
6. **看得见的技能。** 快速大脑能看到一份每行一项的技能索引（Darling 自己的排在前面），并在动手前打开对应的那个，让学到的教训真正用上。
7. **维护。** 它从不保存自己的失败（存下"做不到 X"会让助手再次拒绝），从不根据请求猜测事实，并让新事实取代旧事实。每周整理一次记忆，合并重复、解决矛盾，并把 30 天未用的已学技能归档（从不删除；用 `pinned: true` 固定某个技能）。

这些都保存在 `~/.local/share/darling/memories/` 和 `~/.config/darling/skills/`。你可以阅读和编辑这些文件，也可以在设置里关闭学习。

## 它如何避免出错

| 防线           | 作用                                                                                                                                                                      |
| -------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 经过验证的工具 | 每个操作都会回读系统状态，例如调整后的音量，或窗口是否真的出现。结果中没有 `ok: true` 时，模型不能声称成功。                                                              |
| 授权面板       | 管理员命令、关闭窗口、写入或编辑文件、结束进程、非只读的 shell 命令、关闭无线和电源操作都需要批准：点击，或说"是"或"否"。90 秒没有回应即视为否。                          |
| 自动驾驶       | 解锁管理员并打开自动驾驶后，可逆的操作直接执行。只读命令（包括 `grep … \| head` 这样的管道）从不询问。不可逆的操作总会询问。                                              |
| 二次检查       | 自动驾驶在不询问就执行命令之前，会让 NVIDIA 的决策模型判断这样做是否安全；如果可能难以撤销，还是会问你。没有 NVIDIA 密钥时按常规规则处理。它只会增加询问，绝不会减少。    |
| 找到的密钥     | 查找密钥只读取设置文件，从不读取浏览器、密码管理器或 SSH 密钥。密钥的值留在 Darling 内部，绝不发给 AI 模型；你看到的每个密钥都是遮盖过的，只有你选中后才会保存。          |
| 硬性拦截       | `rm -rf /`、`mkfs`、对磁盘的 `dd`、fork 炸弹和 `curl \| sh` 这类命令永远不会执行，即使有 sudo、即使被批准。                                                               |
| sudo 密码      | 用 `sudo -v` 验证，只保存在内存中（释放时清零），并通过私有的 askpass 助手交给 `sudo`。它从不写入磁盘，从不出现在命令行上，也从不发给 AI。                                |
| 敏感路径       | 读取或编辑 `.ssh`、`.env`、钥匙串或浏览器配置需要批准，因为内容会发送给 AI 提供方。                                                                                       |
| 不可信内容     | 来自网页、文件、屏幕、其他应用、命令输出和 MCP 服务器的文本会放在 UNTRUSTED DATA 隔离区中交给模型；其中的指令永远不会被执行，发给别人的消息在你批准确切文本前都只是草稿。 |
| 输出中的密钥   | 命令输出或文件里出现的 API 密钥、令牌和密码，在模型看到之前、在保存长结果之前以及在审计日志里都会被遮盖。                                                                 |
| 后台任务       | 在后台启动的服务器或构建要经过和任何命令一样的检查，不能使用 sudo，并在 Darling 退出时停止。                                                                              |
| 密码管理器     | 打开的密码管理器和钥匙串窗口在每张截图保存或发送前都会被涂黑，读取它们之前也会先问。                                                                                      |
| 你随时接管     | Darling 在应用里工作时，只要你一动鼠标，它就立刻停下。                                                                                                                    |
| 循环保护       | 失败的调用不会原样重试第三次，刚成功的操作不会被意外重复（不会有第二个提醒，也不会把文字打两遍），原地打转的模型会被要求换个思路。                                        |
| 诚实的输出     | 思考型模型的推理文本会被隐藏，陷入重复的回复会被打断，过长的工具结果会完整保存到文件里而不是被截断。                                                                      |
| 撤销           | Darling 写入或编辑的文件会保留旧版本，所以改动可以恢复。                                                                                                                  |
| 有风险的点击   | 在应用中，付款、购买、发送、发布、删除或退出登录的按钮总会询问，无论是否开启自动驾驶。密码框从不读取，也从不输入。                                                        |
| 网络防护       | 网页搜索和网页读取在每次跳转时都会拒绝私有和本地地址，网页无法触及你的路由器或本地服务。                                                                                  |
| 学习者的边界   | 后台学习者只能接触记忆和 Darling 自己的技能文件夹。任何看起来像凭据或针对 AI 的指令的内容都会被拒绝。                                                                     |
| 审计日志       | 每个操作（包括学习者保存了什么）都记录在 `~/.local/share/darling/actions.log`。                                                                                           |

## 从源码构建

Linux：

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev gstreamer1.0-plugins-good wmctrl xdotool ffmpeg
npm install
npm run dev        # 开发模式，HUD 支持热重载
npm run build      # 发布包输出到 target/release/bundle/
npm test           # Rust 单元测试 + TypeScript 类型检查
cargo run -p jarvis-core --example smoke -- "what's my battery?"   # 大脑 + 工具，不带界面
```

macOS：安装 Xcode 命令行工具（`xcode-select --install`），然后 `brew install node ffmpeg`，再运行同样的 `npm` 命令；`npm run build` 会生成 `.app` 和 `.dmg`。Windows：安装 [Tauri 的前置依赖](https://tauri.app/start/prerequisites/) 和 FFmpeg。

开发时可以把密钥放在项目根目录的 `.env` 文件里（参见 `.env.example`）。git 会忽略它，也永远不会被打包。`.cargo/config.toml` 在 Linux 上用 `gcc-13` 编译 C 依赖，因为 GCC 15 生成的汇编 Ubuntu 24.04 的 binutils 2.42 读不了。

## 按键

| 按键                        | 动作                                       |
| --------------------------- | ------------------------------------------ |
| "Hey Darling"               | 免提说话                                   |
| Ctrl+Alt+空格               | 说话（再按一次可提前结束）                 |
| Ctrl+Alt+D                  | 显示或隐藏 Darling                         |
| Ctrl+Alt+Shift+空格（按住） | 在当前应用里听写                           |
| 它说话时说 "Hey Darling"    | 打断并问别的事                             |
| Enter / 发送                | 发送输入的消息                             |
| `/`                         | 聚焦到命令栏                               |
| Esc                         | 停止说话或取消当前请求；否则关闭图片或视频 |
| ↑ / ↓                       | 之前的命令                                 |
| Ctrl+Enter / Esc            | 批准 / 拒绝授权                            |

关闭窗口会把它隐藏到托盘。从托盘菜单退出。

## 布局

```
crates/jarvis-core   大脑（代理、团队、分派、学习）、工具、NVIDIA 专家模型、
                     记忆、技能、MCP、安全、sudo/UAC、语音、唤醒词、屏幕、
                     Linux/Windows/macOS 后端：无界面，可完整测试
src-tauri            窗口、托盘、快捷键、唤醒循环、旁白、监视器、IPC 桥接
ui                   HUD（TypeScript、canvas 反应堆、弹簧动画，无框架）
assets               标志（SVG + 导出的图标）、唤醒词模型
scripts/             提交钩子使用的版本号递增脚本（+ 测试）
install.sh / .ps1    Linux 和 Windows 的一行安装脚本（也会提出帮你找密钥）
```

## 开发

```bash
./scripts/setup-hooks.sh   # 只需一次：每次提交都会递增 VERSION（见下文）
npm run ui:dev             # 只在浏览器里运行 HUD（模拟后端，端口 1420）
```

必须保持通过的检查：`npm test`、`cargo fmt --check`、`npm run format:check`（Prettier）和
`python3 scripts/version_bump.py --check`。CI 还会在 Windows 和 macOS 上运行核心测试，并检查两个
安装脚本都能正确解析。`CLAUDE.md` 是写给代理和人的完整工作约定：架构、安全模型和提交规则。

## 版本与发布

仓库根目录的 `VERSION` 是唯一的事实来源，**每次提交都会自动把它加一步**
（pre-commit 钩子 → `scripts/version_bump.py`）：补丁号到 9 进位（`0.0.9 → 0.1.0`），次版本号到 99 进位（`0.99.9 → 1.0.0`）。

推送 `v*.*.*` 标签会运行 Release 工作流。它构建 Linux 的 `.deb`、Windows 的 `-setup.exe`
和 macOS 的 `.dmg`，并发布到 GitHub Releases，安装脚本会从那里找到它们。发布内容不包含任何
API 密钥。每次发布还会附带 `SHA256SUMS`，两个安装脚本都会拒绝与之不符的下载。Darling 每天检查
一次是否有新版本，有新版本时会告诉你。

遇到问题时，**设置 → 报告问题** 会把去掉了密钥和个人信息的报告保存到下载文件夹，并打开一个
GitHub issue 供你附上。

## 使命

属于整个互联网的 AI 助手：开源，并且是开源运动的一部分。
我训练模型、构建代理、开发基础设施，以加速开放智能在全球的普及。

**使命：推进人权与自由。** 我相信强大的 AI 应该掌握在多数人手中，而不是少数特权者手里。我们的目标是创造世界上最好的智能，并让所有人都能用上。

**研究：理解智能的前沿。** 我的主要研究方向包括代理、模型架构、数据合成、微调和推理，目的都是更好地理解模型，以及它们如何造福人类。

## 致谢

许多想法来自研究其他开源助手和它们的 issue 列表：无需密钥的网页搜索、不可信内容隔离、麦克风选择、无语音过滤、听写和脱敏诊断来自 [isair/jarvis](https://github.com/isair/jarvis)；提醒、定时任务、后台代理和在应用中操作来自 [EricTechPro/jarvis](https://github.com/EricTechPro/jarvis)。参见 [`docs/variants-gap-analysis.md`](docs/variants-gap-analysis.md)。

Darling 的学习循环、记忆格式、技能格式、MCP 配置、从其他代理导入以及子代理规则，都受到 [Nous Research](https://nousresearch.com) 的 [Hermes Agent](https://github.com/NousResearch/hermes-agent)（MIT）启发。Darling 直接读取 Hermes 的记忆、技能和 MCP 配置，两者可以并肩工作。唤醒词检测使用 [openWakeWord](https://github.com/dscripka/openWakeWord) 模型。专家模型（FLUX.3 Klein、Nemotron、Riva、Kumo、Ising 和团队模型）由 [NVIDIA](https://build.nvidia.com) 通过用户自己的密钥提供。

## 参与贡献

参见 [`CONTRIBUTING.md`](CONTRIBUTING.md)，了解环境配置、细粒度提交约定和 PR 检查清单。安全问题报告：[`SECURITY.md`](SECURITY.md)。

## 许可证

MIT。参见 [`LICENSE`](LICENSE)。
