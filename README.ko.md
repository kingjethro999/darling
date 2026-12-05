<p align="center"><img src="assets/logo.svg" width="120" alt="Darling 로고" /></p>

# Darling

HUD 인터페이스와 머신에 대한 실제 제어 기능을 갖춘 네이티브 Linux 데스크톱 어시스턴트입니다. 어디에서든 **"Hey Darling"** 이라고 말하세요. Tauri 2로 구축되었습니다: 시스템 WebKit 뷰 안의 Rust 백엔드라 빠르게 시작하고 메모리를 적게 사용합니다.

[![CI](https://github.com/kingjethro999/darling/actions/workflows/ci.yml/badge.svg)](https://github.com/kingjethro999/darling/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kingjethro999/darling?label=version)](https://github.com/kingjethro999/darling/tags)

**다른 언어로 읽기:** [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (BR)](README.pt.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh.md) · [Русский](README.ru.md)

![Darling HUD](assets/readme-hud.png)

## 무엇을 하나요

- **웨이크 워드와 음성.** "Hey Darling"은 기기에서 감지됩니다 (ONNX Runtime의 openWakeWord 모델; 말을 하기 전까지 오디오는 머신 밖으로 나가지 않습니다). 웨이크 문구 직후에 말한 내용은 유지되며, 말을 멈추면 듣기도 멈춥니다. Ctrl+Alt+Space로도 듣기를 시작할 수 있습니다.
- **말로 답합니다.** 답변이 완성되는 대로 음성으로 읽어 줍니다 — 답변당 음성 요청 1회로, 무료 클라우드 음성 할당량 안에 머무릅니다 — OpenRouter를 통한 Fish Audio를 사용하며, 시스템 음성(`spd-say`)이 자동 폴백입니다. 음성은 세 가지(여성, 남성, 친근함)가 있습니다. 설정에서 바꾸거나 "switch to the male voice"라고만 말하세요.
- **데스크톱을 제어합니다.** 앱과 창을 열고, 포커스하고, 닫고, 배열할 수 있습니다; 볼륨, 밝기, 음소거를 설정합니다; 미디어 플레이어를 제어합니다; Wi-Fi, Bluetooth, 타이머, 알림, 클립보드를 관리합니다; 텍스트를 입력하고 키를 누릅니다; 파일과 URL을 엽니다; 잠그고, 절전하고, 재부팅합니다.
- **관리자 작업.** sudo로 패키지를 설치하고, 업데이트를 실행하고, 시스템 설정을 변경할 수 있습니다. 비밀번호로 잠금을 해제하며, 모든 명령에는 여전히 사용자의 승인이 필요합니다.
- **보고 검색합니다.** 비전 모델로 보내는 스크린샷을 통해 화면을 읽고, Tavily를 통해 웹을 검색합니다.
- **중앙 컴포저.** 아래 중앙의 떠 있는 알약(마이크, 입력, 음성 토글, 전송) — 모든 창 상태에서 말하거나 입력할 수 있는 하나의 분명한 자리입니다.
- **실시간 텔레메트리.** CPU, 메모리, 디스크, 네트워크, 배터리, 볼륨, 밝기를 직접 드래그할 수 있는 슬라이더와 함께 표시합니다.

## 실수를 방지하는 방법

| 계층             | 역할                                                                                                                                                                                                                                                                 |
| ---------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 검증된 도구       | 모든 동작은 시스템 상태를 다시 읽습니다; 예를 들어 설정 후의 볼륨이나 창이 실제로 나타났는지 여부입니다. 결과가 `ok: true`라고 말하지 않는 한 모델은 성공을 주장할 수 없습니다.                                                                                            |
| 승인 시트         | 관리자(sudo) 명령, 창 닫기, 파일 쓰기, 프로세스 종료, 읽기 전용이 아닌 셸 명령, 무선 끄기, 전원 동작은 모두 사용자의 승인이 필요합니다. 시트는 90초간 응답이 없으면 거부합니다.                                                                                                |
| 하드 블록         | `rm -rf /`, `mkfs`, 디스크에 대한 `dd`, 포크 폭탄, `curl \| sh` 같은 명령은 sudo로도, 승인되어도 결코 실행되지 않습니다.                                                                                                                                                    |
| Sudo 비밀번호     | Darling이 시작될 때 물으며 `sudo -v`로 확인합니다. 메모리(해제 시 0으로 지움)에만 보관되고 비공개 askpass 헬퍼를 통해 `sudo`에 전달됩니다. 디스크에 쓰이지 않고, 커맨드 라인에 실리지 않고, AI에 보내지지 않습니다. Darling이 종료될 때나 방패를 클릭할 때 잊힙니다. |
| 민감한 경로       | `.ssh`, `.env`, 키링, 브라우저 프로필을 읽으려면 승인이 필요합니다. 내용이 AI 제공자에게 가기 때문입니다.                                                                                                                                                                      |
| 로컬 빠른 경로    | "volume 30", "mute", "next song", "open firefox", "lock" 같은 모호하지 않은 명령은 모델 없이 약 100ms에 로컬에서 실행됩니다.                                                                                                                                                |
| 제공자 폴백       | 먼저 Groq, 그다음 Gemini, NVIDIA, OpenRouter를 시도합니다. 제공자는 텍스트가 표시되기 전에만 전환합니다.                                                                                                                                                                      |
| 감사 로그         | 모든 동작은 `~/.local/share/darling/actions.log`에 기록됩니다.                                                                                                                                                                                                                  |

## 설정

일회성 시스템 패키지:

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev gstreamer1.0-plugins-good wmctrl xdotool ffmpeg
```

키는 이 폴더의 `.env`에서, 또는 설치된 빌드의 경우 `~/.config/darling/.env`에서 읽습니다:

| 변수                                                         | 용도                                                              |
| ------------------------------------------------------------ | ----------------------------------------------------------------- |
| `GROQ_API_KEY`, `GROQ_MODEL`                                 | 메인 브레인과 음성 전사 (음성에 필수)                             |
| `GEMINI_API_KEY`, `NVIDIA_API_KEY`, `OPENROUTER_API_KEY`     | 폴백 브레인; OpenRouter는 음성도 제공합니다                       |
| `TAVILY_API_KEY`                                             | 웹 검색                                                           |
| `DARLING_TTS`                                                | `cloud` (기본값), `system` (spd-say) 또는 `off`                   |

이름, 음성, 토글은 `~/.config/darling/prefs.json`에 저장됩니다. 비밀번호는 거기에나 다른 곳에나 저장되지 않습니다.

웨이크 워드 모델은 `assets/`에 있으며(`melspectrogram.onnx`, `embedding_model.onnx`, `hey_darling.onnx` + `.data`), 릴리스 빌드에 번들로 포함됩니다.

## 실행

```bash
npm install
npm run dev        # 개발, HUD 핫 리로드 포함
npm run build      # 릴리스 .deb (target/release/bundle/deb/)
npm test           # Rust 단위 테스트 + TypeScript 타입 검사
cargo run -p jarvis-core --example smoke -- "what's my battery?"   # 브레인 + 도구, UI 없음
```

`.cargo/config.toml`은 C 의존성을 `gcc-13`으로 빌드합니다. 이 머신의 GCC 15는 Ubuntu 24.04의 binutils 2.42가 읽을 수 없는 어셈블리를 냅니다.

## 키

| 키               | 동작                                          |
| ---------------- | --------------------------------------------- |
| "Hey Darling"    | 핸즈프리로 말하기                              |
| Ctrl+Alt+Space   | 말하기 (다시 누르면 일찍 중단)                  |
| Ctrl+Alt+D       | Darling 표시 또는 숨기기                        |
| Enter / 전송     | 입력한 메시지 보내기                            |
| `/`              | 명령 바에 포커스                                |
| Esc              | 말하기 중단 또는 현재 요청 취소                 |
| ↑ / ↓            | 이전 명령                                       |
| Ctrl+Enter / Esc | 승인 / 승인 거부                                |

창을 닫으면 트레이로 숨겨집니다. 트레이 메뉴에서 종료하세요.

## 레이아웃

```
crates/jarvis-core   브레인, 도구, 안전, sudo, 음성, 웨이크 워드, 스크린 캡처 — UI 없음, 완전 테스트 가능
src-tauri            창, 트레이, 핫키, 웨이크 루프, IPC 브리지
ui                   HUD (TypeScript, 캔버스 리액터, 스프링 모션 — 프레임워크 없음)
assets               로고 (SVG + 내보낸 아이콘), 웨이크 워드 모델
scripts/             커밋 훅이 사용하는 버전 범퍼 (+ 테스트)
.githooks/           커밋된 git 훅 (scripts/setup-hooks.sh로 활성화)
```

## 개발

```bash
./scripts/setup-hooks.sh   # 한 번만: 모든 커밋이 VERSION을 올립니다 (아래 참조)
npm run ui:dev             # 브라우저에서 HUD만 (목 백엔드, 포트 1420)
```

녹색을 유지해야 하는 검사: `npm test`, `cargo fmt --check`,
그리고 `python3 scripts/version_bump.py --check` (모든 미러 버전이 동기화됨).
`CLAUDE.md` 파일은 에이전트와 인간을 위한 전체 작업 합의입니다 —
아키텍처, 안전 모델, 커밋 규칙 포함.

## 버전 관리와 릴리스

저장소 루트의 `VERSION`이 유일한 진실 공급원이며, **모든 커밋이
자동으로 한 단계 올립니다** (pre-commit 훅 -> `scripts/version_bump.py`,
Cargo, npm, Tauri 설정에 미러링됨):

- 패치는 9에서 올림: `0.0.9 -> 0.1.0`
- 마이너는 99에서 올림: `0.99.9 -> 1.0.0`
- 따라서 커밋 1은 `v0.0.1`, 커밋 10은 `v0.1.0`입니다

태그는 마일스톤마다 수동으로 자릅니다; `v*.*.*` 태그를 푸시하면 Release
워크플로가 실행되어 `.deb`를 빌드하고 GitHub 릴리스를 게시합니다. 전체 규칙:
[`CLAUDE.md`](CLAUDE.md#versioning-the-rules--follow-exactly).

## 기여

설정, 세밀한 커밋 컨벤션, PR 체크리스트는 [`CONTRIBUTING.md`](CONTRIBUTING.md)를 참조하세요. 보안 보고: [`SECURITY.md`](SECURITY.md).

## 라이선스

MIT — [`LICENSE`](LICENSE)를 참조하세요.
