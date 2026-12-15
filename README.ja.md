<p align="center"><img src="assets/logo.svg" width="120" alt="Darling ロゴ" /></p>

# Darling

> **Note:** this translation predates Darling's installers, Windows support, deep team and learning loop. The [English README](README.md) is current.

HUD インターフェースとマシンへの実制御を備えた、ネイティブ Linux デスクトップアシスタント。どこからでも **「Hey Darling」** と言ってください。Tauri 2 で構築：システム WebKit ビュー内の Rust バックエンドにより、高速起動と低メモリ使用を実現します。

[![CI](https://github.com/kingjethro999/darling/actions/workflows/ci.yml/badge.svg)](https://github.com/kingjethro999/darling/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kingjethro999/darling?label=version)](https://github.com/kingjethro999/darling/tags)

**このドキュメントは他の言語でも読めます:** [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (BR)](README.pt.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh.md) · [Русский](README.ru.md)

![Darling HUD](assets/readme-hud.png)

## できること

- **ウェイクワードと音声。** 「Hey Darling」はオンデバイスで検出されます（ONNX Runtime 上の openWakeWord モデル。発話するまで音声がマシンの外に出ることはありません）。ウェイクフレーズ直後に話した内容は保持され、話すのをやめるとリスニングも止まります。Ctrl+Alt+Space でもリスニングを開始できます。
- **声で返答します。** 返信は完成した時点で音声化されます（返信ごとに音声リクエスト1回で、無料クラウド音声枠内に収めます）。Fish Audio（OpenRouter 経由）を使用し、システム音声（`spd-say`）が自動フォールバックです。声は3種類（女性、男性、フレンドリー）あります。設定で切り替えるか、「switch to the male voice」と言うだけです。
- **デスクトップを制御します。** アプリやウィンドウを開く・フォーカスする・閉じる・配置する、音量・輝度・ミュートを設定する、メディアプレイヤーを制御する、Wi-Fi・Bluetooth・タイマー・通知・クリップボードを管理する、テキストを入力したりキーを押したりする、ファイルやURLを開く、ロック・サスペンド・再起動する、といったことが可能です。
- **管理タスク。** sudo でパッケージのインストール、アップデートの実行、システム設定の変更ができます。パスワードでロック解除し、各コマンドには依然としてあなたの承認が必要です。
- **画面を見て、検索します。** ビジョンモデルに送信するスクリーンショットで画面を読み取り、Tavily でウェブを検索します。
- **中央配置のコンポーザー。** 下部中央の浮動ピル（マイク、入力、音声切替、送信）—あらゆるウィンドウ状態で、話す／入力する唯一の明らかな場所です。
- **ライブテレメトリ。** CPU、メモリ、ディスク、ネットワーク、バッテリー、音量、輝度を、直接ドラッグできるスライダーとともに表示します。

## 間違いを防ぐ仕組み

| レイヤー                 | 役割                                                                                                                                                                                                                                                                                                                             |
| ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 検証済みツール           | すべてのアクションはシステム状態を読み戻します。例えば、設定後の音量や、ウィンドウが実際に現れたかどうかです。結果が `ok: true` と言わない限り、モデルは成功を主張できません。                                                                                                                                                   |
| 承認シート               | 管理（sudo）コマンド、ウィンドウを閉じる、ファイルに書き込む、プロセスを終了する、読み取り専用でないシェルコマンド、無線をオフにする、電源アクションはすべてあなたの承認が必要です。回答がなければシートは90秒で拒否します。                                                                                                     |
| ハードブロック           | `rm -rf /`、`mkfs`、ディスクへの `dd`、フォークボム、`curl \| sh` のようなコマンドは、sudo でも、承認されても、決して実行されません。                                                                                                                                                                                            |
| sudo パスワード          | Darling 起動時に求められ、`sudo -v` で確認されます。メモリ内でのみ保持され（解放時にゼロ化）、非公開の askpass ヘルパーを通して `sudo` に渡されます。ディスクに書かれることは決してなく、コマンドラインに載ることも決してなく、AI に送信されることも決してありません。Darling 終了時やシールドをクリックしたときに忘れられます。 |
| センシティブパス         | `.ssh`、`.env`、キーリング、ブラウザプロファイルを読み取るには承認が必要です。内容が AI プロバイダに送信されるためです。                                                                                                                                                                                                         |
| ローカル高速パス         | 「volume 30」「mute」「next song」「open firefox」「lock」のような曖昧さのないコマンドは、モデルを介さず約100msでローカルに実行されます。                                                                                                                                                                                        |
| プロバイダフォールバック | 最初に Groq、その後 Gemini、NVIDIA、OpenRouter を試します。プロバイダを切り替えるのは、テキストが表示される前だけです。                                                                                                                                                                                                          |
| 監査ログ                 | すべてのアクションは `~/.local/share/darling/actions.log` に記録されます。                                                                                                                                                                                                                                                       |

## セットアップ

一度だけのシステムパッケージ：

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev gstreamer1.0-plugins-good wmctrl xdotool ffmpeg
```

キーはこのフォルダの `.env` から、インストール版では `~/.config/darling/.env` から読み取られます：

| 変数                                                     | 用途                                                     |
| -------------------------------------------------------- | -------------------------------------------------------- |
| `GROQ_API_KEY`, `GROQ_MODEL`                             | メインの頭脳と音声文字起こし（音声に必須）               |
| `GEMINI_API_KEY`, `NVIDIA_API_KEY`, `OPENROUTER_API_KEY` | フォールバックの頭脳。OpenRouter は音声も提供します      |
| `TAVILY_API_KEY`                                         | ウェブ検索                                               |
| `DARLING_TTS`                                            | `cloud`（デフォルト）、`system`（spd-say）、または `off` |

名前、声、トグルは `~/.config/darling/prefs.json` に保存されます。パスワードがそこにもどこにも保存されることはありません。

ウェイクワードモデルは `assets/` にあり（`melspectrogram.onnx`、`embedding_model.onnx`、`hey_darling.onnx` + `.data`）、リリースビルドにバンドルされます。

## 実行

```bash
npm install
npm run dev        # 開発用。HUD のホットリロード付き
npm run build      # リリース .deb（target/release/bundle/deb/）
npm test           # Rust ユニットテスト + TypeScript 型検査
cargo run -p jarvis-core --example smoke -- "what's my battery?"   # 頭脳＋ツール、UI なし
```

`.cargo/config.toml` は C 依存関係を `gcc-13` でビルドします。このマシンの GCC 15 は、Ubuntu 24.04 の binutils 2.42 が読めないアセンブリを出力します。

## キー

| キー             | アクション                                   |
| ---------------- | -------------------------------------------- |
| 「Hey Darling」  | ハンズフリーで話す                           |
| Ctrl+Alt+Space   | 話す（もう一度押すと早く止められます）       |
| Ctrl+Alt+D       | Darling を表示／非表示                       |
| Enter / 送信     | 入力したメッセージを送信                     |
| `/`              | コマンドバーにフォーカス                     |
| Esc              | 発話を止めるか、現在のリクエストをキャンセル |
| ↑ / ↓            | 以前のコマンド                               |
| Ctrl+Enter / Esc | 承認を承認／拒否                             |

ウィンドウを閉じるとトレイに隠れます。終了はトレイメニューから行ってください。

## レイアウト

```
crates/jarvis-core   頭脳、ツール、安全性、sudo、音声、ウェイクワード、画面キャプチャ — UI なし、完全テスト可能
src-tauri            ウィンドウ、トレイ、ホットキー、ウェイクループ、IPC ブリッジ
ui                   HUD（TypeScript、canvas リアクター、スプリングモーション — フレームワークなし）
assets               ロゴ（SVG＋書き出しアイコン）、ウェイクワードモデル
scripts/             コミットフックで使うバージョンバンパー（＋テスト）
.githooks/           コミット済み git フック（scripts/setup-hooks.sh で有効化）
```

## 開発

```bash
./scripts/setup-hooks.sh   # 一度だけ：すべてのコミットで VERSION を上げる（下記参照）
npm run ui:dev             # ブラウザでの HUD のみ（モックバックエンド、ポート 1420）
```

緑を保つべきチェック：`npm test`、`cargo fmt --check`、そして
`python3 scripts/version_bump.py --check`（ミラーされたすべてのバージョンが同期していること）。
`CLAUDE.md` ファイルが、エージェントと人間向けの完全な作業合意です —
アーキテクチャ、セキュリティモデル、コミット規則を含みます。

## バージョニングとリリース

リポジトリルートの `VERSION` が唯一の情報源であり、**すべてのコミットで
自動的に1ステップ進みます**（pre-commit フック -> `scripts/version_bump.py`、
Cargo、npm、Tauri の設定にミラーされます）：

- パッチは9で繰り上がります：`0.0.9 -> 0.1.0`
- マイナーは99で繰り上がります：`0.99.9 -> 1.0.0`
- したがって、コミット1は `v0.0.1`、コミット10は `v0.1.0` です

タグはマイルストーンごとに手動で切ります。`v*.*.*` タグをプッシュすると Release
ワークフローが実行され、`.deb` をビルドして GitHub リリースを公開します。完全な規則：
[`CLAUDE.md`](CLAUDE.md#versioning-the-rules--follow-exactly)。

## コントリビューション

セットアップ、細粒度コミット規約、PR チェックリストについては [`CONTRIBUTING.md`](CONTRIBUTING.md) を参照してください。セキュリティ報告：[`SECURITY.md`](SECURITY.md)。

## ライセンス

MIT — [`LICENSE`](LICENSE) を参照してください。
