<p align="center"><img src="assets/logo.svg" width="120" alt="Darling 徽标" /></p>

# Darling

一款带 HUD 界面、可真实控制机器的原生 Linux 桌面助手。随处说一声 **"Hey Darling"** 即可。它用 Tauri 2 构建：Rust 后端运行在系统 WebKit 视图中，启动快、内存占用低。

[![CI](https://github.com/kingjethro999/darling/actions/workflows/ci.yml/badge.svg)](https://github.com/kingjethro999/darling/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kingjethro999/darling?label=version)](https://github.com/kingjethro999/darling/tags)

**其他语言版本：** [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (BR)](README.pt.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh.md) · [Русский](README.ru.md)

![Darling HUD](assets/readme-hud.png)

## 它能做什么

- **唤醒词与语音。** "Hey Darling" 在设备端检测（ONNX Runtime 上的 openWakeWord 模型；在你说出它之前，音频不会离开本机）。唤醒短语之后你说的话会被保留，你停下说话时聆听也随之停止。Ctrl+Alt+空格也可以开始聆听。
- **出声回复。** 回复一完成就朗读出来——每条回复一次语音请求，以留在免费云语音配额内——通过 OpenRouter 的 Fish Audio，并以系统语音（`spd-say`）作为自动兜底。共有三种声音（女声、男声、亲切）。可在设置里切换，或直接说 "switch to the male voice"。
- **控制桌面。** 它可以打开、聚焦、关闭和排列应用与窗口；设置音量、亮度和静音；控制媒体播放器；管理 Wi-Fi、蓝牙、计时器、通知和剪贴板；输入文本和按键；打开文件和 URL；锁定、挂起或重启。
- **管理员任务。** 它可以用 sudo 安装软件包、运行更新和更改系统设置。你用密码解锁它，每个命令仍需你的批准。
- **看屏幕、搜网页。** 它可以通过发送给视觉模型的截图读取你的屏幕，也可以通过 Tavily 搜索网页。
- **居中输入框。** 底部中央的悬浮胶囊（麦克风、输入框、语音开关、发送）——在任何窗口状态下说话或输入的唯一显眼位置。
- **实时遥测。** CPU、内存、磁盘、网络、电池、音量和亮度，滑杆可直接拖动。

## 它如何避免出错

| 层级       | 作用                                                                                                                                                                                                   |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 已验证的工具 | 每个动作都会回读系统状态，例如设置后回读音量，或窗口是否真的出现。除非结果是 `ok: true`，模型不得声称成功。                                                                                             |
| 授权单       | 管理员（sudo）命令、关闭窗口、写入文件、终止进程、非只读 shell 命令、关闭无线电和电源操作都需要你的批准。90 秒无答复则授权单自动拒绝。                                                                      |
| 硬性拦截     | `rm -rf /`、`mkfs`、对磁盘的 `dd`、fork 炸弹和 `curl \| sh` 这类命令永远不会运行，即使有 sudo、即使已批准。                                                                                                  |
| Sudo 密码    | Darling 启动时索要，并用 `sudo -v` 验证。它只保存在内存中（释放时清零），通过私有的 askpass 辅助程序传给 `sudo`。它从不写入磁盘，从不出现在命令行上，也从不发送给 AI。退出 Darling 或点击盾牌时即被遗忘。 |
| 敏感路径     | 读取 `.ssh`、`.env`、钥匙串或浏览器配置文件需要批准，因为内容会被发送给 AI 提供商。                                                                                                                      |
| 本地快速路径 | "volume 30"、"mute"、"next song"、"open firefox"、"lock" 这类无歧义命令在本地约 100ms 内完成，不经模型。                                                                                                  |
| 提供商兜底   | 先试 Groq，再试 Gemini、NVIDIA 和 OpenRouter。只在任何文本显示之前才切换提供商。                                                                                                                            |
| 审计日志     | 每个动作都记录在 `~/.local/share/darling/actions.log`。                                                                                                                                                      |

## 安装

一次性系统依赖：

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev gstreamer1.0-plugins-good wmctrl xdotool ffmpeg
```

密钥从本文件夹的 `.env` 读取；安装版则从 `~/.config/darling/.env` 读取：

| 变量                                                         | 用途                                            |
| ------------------------------------------------------------ | ----------------------------------------------- |
| `GROQ_API_KEY`, `GROQ_MODEL`                                 | 主大脑和语音转录（语音功能必需）                |
| `GEMINI_API_KEY`, `NVIDIA_API_KEY`, `OPENROUTER_API_KEY`     | 备用大脑；OpenRouter 也提供语音                 |
| `TAVILY_API_KEY`                                             | 网页搜索                                        |
| `DARLING_TTS`                                                | `cloud`（默认）、`system`（spd-say）或 `off`     |

你的名字、声音和开关保存在 `~/.config/darling/prefs.json`。密码从不保存在那里或任何地方。

唤醒词模型位于 `assets/`（`melspectrogram.onnx`、`embedding_model.onnx`、`hey_darling.onnx` + `.data`），并打包进发布版本。

## 运行

```bash
npm install
npm run dev        # 开发模式，HUD 热重载
npm run build      # 发布 .deb，位于 target/release/bundle/deb/
npm test           # Rust 单元测试 + TypeScript 类型检查
cargo run -p jarvis-core --example smoke -- "what's my battery?"   # 大脑 + 工具，无界面
```

`.cargo/config.toml` 用 `gcc-13` 构建 C 依赖。本机的 GCC 15 会生成 Ubuntu 24.04 的 binutils 2.42 无法读取的汇编。

## 按键

| 按键             | 动作                                      |
| ---------------- | ------------------------------------------- |
| "Hey Darling"    | 免提对话                                      |
| Ctrl+Alt+空格    | 对话（再按一次可提前停止）                    |
| Ctrl+Alt+D       | 显示或隐藏 Darling                            |
| Enter / 发送     | 发送输入的消息                                |
| `/`              | 聚焦命令栏                                      |
| Esc              | 停止朗读或取消当前请求                          |
| ↑ / ↓            | 上一条命令                                      |
| Ctrl+Enter / Esc | 批准 / 拒绝授权                                 |

关闭窗口会把它藏到托盘。从托盘菜单退出。

## 布局

```
crates/jarvis-core   大脑、工具、安全、sudo、语音、唤醒词、屏幕捕获 — 无界面，可完全测试
src-tauri            窗口、托盘、快捷键、唤醒循环、IPC 桥
ui                   HUD（TypeScript、canvas 反应堆、弹簧动效 — 无框架）
assets               徽标（SVG + 导出的图标）、唤醒词模型
scripts/             提交钩子使用的版本递增器（+ 测试）
.githooks/           已提交的 git 钩子（通过 scripts/setup-hooks.sh 激活）
```

## 开发

```bash
./scripts/setup-hooks.sh   # 一次：每个提交都会递增 VERSION（见下文）
npm run ui:dev             # 仅浏览器中的 HUD（模拟后端，端口 1420）
```

必须保持绿色的检查：`npm test`、`cargo fmt --check`，以及
`python3 scripts/version_bump.py --check`（所有镜像版本同步）。
`CLAUDE.md` 文件是供智能体与人类共同遵循的完整工作约定——
包含架构、安全模型和提交规则。

## 版本与发布

仓库根目录的 `VERSION` 是唯一事实来源，**每个提交都会自动递增一步**（pre-commit 钩子 -> `scripts/version_bump.py`，并镜像到 Cargo、npm 和 Tauri 配置）：

- 补丁号到 9 进位：`0.0.9 -> 0.1.0`
- 次版本号到 99 进位：`0.99.9 -> 1.0.0`
- 因此第 1 次提交是 `v0.0.1`，第 10 次提交是 `v0.1.0`

标签在里程碑时手动创建；推送 `v*.*.*` 标签会触发 Release 工作流，构建 `.deb` 并发布 GitHub Release。完整规则见：
[`CLAUDE.md`](CLAUDE.md#versioning-the-rules--follow-exactly)。

## 参与贡献

安装方法、细粒度提交约定和 PR 清单见 [`CONTRIBUTING.md`](CONTRIBUTING.md)。安全报告：[`SECURITY.md`](SECURITY.md)。

## 许可证

MIT——见 [`LICENSE`](LICENSE)。
