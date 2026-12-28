# Teletype

**Talk instead of type. Private, fast, and entirely on your machine.**

Teletype is a cross-platform voice dictation app. Hold a key, say what you mean,
and let go. Your words are transcribed on-device, tidied up, and typed straight
into whatever app your cursor is in. No cloud, no account, no subscription.

```
[ hold ⌘⇧Space ]  "so the, uh, deploy went out this morning and it's all good"
[ release       ]  →  "The deploy went out this morning and it's all good."
                     (typed into whatever you were working in)
```

---

## Why local

The fastest way to get words out of your head is to say them. But the voice
tools that do this well ship your audio to a company's servers. That creates
three problems:

1. **Privacy.** Everything you say is recorded and transmitted. For legal,
   medical, financial, or personal writing, that is a dealbreaker.
2. **Cost.** The private, high-quality tools are monthly subscriptions.
3. **Dependency.** They need the internet, so they fail on a plane, in the
   subway, or in an offline office.

Teletype runs the entire speech-to-text pipeline **on your machine**. It bundles
two open, on-device speech engines (NVIDIA Parakeet TDT and OpenAI Whisper)
that run on your own CPU and GPU. Your microphone audio is processed in memory
and never written to a server. The only network calls the app ever makes are
one-time model downloads, and after that you can stay fully offline.

| | Cloud dictation | Teletype |
|---|---|---|
| Audio leaves your device | Yes | **Never** |
| Account required | Often | **No** |
| Works offline | No | **Yes** (after setup) |
| Cost | Subscription | **Free, open source** |
| Word limits / trial | Common | **None** |

## What it does

Beyond raw transcription, Teletype adds the finishing touches that make spoken
text feel like written text:

- **Automatic cleanup** — capitalization, punctuation, and filler-word removal
  ("um", "uh") run deterministically on every dictation, before any model sees
  the text.
- **Local AI polish** — an optional on-device LLM turns speech into clean,
  structured prose: spoken lists become real lists, run-on sentences become
  paragraphs, and your self-corrections are kept.
- **AutoText snippets** — speak a short phrase and it expands to a full sentence
  or address, or type a `/shortcut` that expands as you go.
- **Text transforms** — sentence case, title case, lower/upper case, strip
  markdown, and trim whitespace, applied automatically or on demand.
- **A personal dictionary** — teach Teletype the names and terms it mishears,
  once, by voice or by typing.
- **Style profiles** — pick how your output reads (casual, professional,
  structured) and route styles per app.
- **Insights** — a local dashboard of words dictated, speaking speed, streaks,
  and the time you have saved versus typing.
- **A plain-text archive** — every dictation is also written to a day-wise
  folder of `.md` files you can browse, search, and back up anywhere.

## Quick start

1. **Install and grant permissions.** On first run the onboarding wizard asks
   for Microphone and Accessibility access. Accessibility is what lets Teletype
   type into other apps.
2. **Download a dictation model.** Open **Models** and download one. Parakeet
   TDT v3 (~640 MB) is recommended for speed and accuracy; Whisper models range
   from Tiny (75 MB) to Large v3 Turbo (~1.6 GB). Downloads are local and
   one-time.
3. **Hold the hotkey and talk.**

   - macOS: `⌘⇧Space`
   - Windows: `Ctrl+Shift+Space`

   Release the key to transcribe and type. The floating pill shows the live
   state: listening, transcribing, done. Change the hotkey in **Settings**.
4. **Shape your output** (all optional): add a polish model on **Models**,
   AutoText snippets, transforms, dictionary words, and a style profile in
   their respective screens. Everything is stored locally.
5. **Review and archive.** **History** lists recent dictations (copy or delete
   any). The full day-wise text archive lives in the folder under
   **Settings → Transcripts**; click "Open folder" to browse it in Finder or
   Explorer.

## The impact

The math is simple. If Teletype transcribes at your speaking rate (~150 wpm)
and typing would have taken 40 wpm, every 1,000 words you dictate saves roughly
21 minutes of typing. The Insights screen measures this from your own usage, so
the time saved is not a marketing number.

Beyond speed, the impact is control:

- Your recordings and transcripts stay in a folder **you** choose.
- There is no word limit, no trial, and no account.
- It works with no internet after the one-time model download.

## Requirements

- **macOS 15.0 or later, on Apple Silicon (M-series)** — the supported target.
  The build floor is 15.0 because ggml-metal's device checks use
  `@available(macOS 15.0)`, and it is set that way in CI and in
  `Cargo.toml`.
- **Intel Macs (x86_64)** — built, but **not supported**, and slower.
  A release now produces an x86_64 `.app` alongside the Apple Silicon one, and
  the updater offers Intel machines their own build. What that does *not* mean:
  the Neural Engine that Parakeet uses does not exist on Intel, so the speech
  engine falls back to the CPU, and Metal on Intel integrated graphics is much
  slower than on Apple Silicon. Expect dictation to be noticeably slower. The
  Intel build is a cross-compile verified on a push, and its job is
  `continue-on-error`, so it can never block an Apple Silicon release. If you
  have an Intel Mac, it is worth trying; if you are deciding whether to buy
  one, do not buy it for Teletype.
- **Windows 10/11** — see [ROADMAP.md §9](ROADMAP.md) for what is and
  is not verified. Treat it as untested.
- **Rust 1.90+**
- **Node.js 24** (CI's pin; 22.22.2+ or 24.15+ also works for the UI build)
- **CMake** and a C/C++ toolchain (`xcode-select --install` on macOS) — used
  to build the speech engines

## Build and run

```bash
# 1. Install the Tauri CLI (if you haven't already)
cargo install tauri-cli --version "2.12.0" --locked

# 2. Build the UI
cd ui && npm install && npm run build && cd ..

# 3. Run the app (first build compiles whisper.cpp + parakeet, a few minutes)
cargo tauri dev
```

To build a distributable bundle:

```bash
cargo tauri build
```

The Tauri CLI is pinned to 2.12.0 because it must match the `tauri` crate
version in `Cargo.lock`; bump the two together (a CLI/crate skew once produced
divergent Windows and macOS builds).

> The first `cargo build` downloads and compiles whisper.cpp v1.9.4 (the
> Parakeet engine). This is slow once; subsequent builds are incremental.

## Architecture

A Rust-first workspace with a Tauri 2 + React frontend. All inference is local.

```
crates/
  teletype-core        Pure Rust: dictation pipeline, text transforms,
                       auto-text, personal dictionary, style profiles,
                       insights, and the day-wise transcript writer
  teletype-speech      Local STT providers (Parakeet + Whisper) and model catalog
  parakeet-sys         Builds whisper.cpp v1.9.4 (parakeet + ggml) via CMake
  teletype-inference   LLM model catalog + local llama-server / OpenAI-compat
                       providers + mock provider
  teletype-desktop     Tauri app: commands, dictation controller, platform impls,
                       escape-recovery spool
ui/                    React screens (Home, Dictation, Insights, Transforms,
                       AutoText, Dictionary, Style, Scratchpad, Models, Settings,
                       Onboarding) + the floating progress pill
```

**Dictation flow:** hotkey → record mic → transcribe (Parakeet or Whisper) →
deterministic cleanup (punctuation, fillers, numbers/dates via ITN) →
dictionary correction → AutoText expansion → local LLM polish (if a model is
loaded) → text transforms → type into the focused app. Every transcript is
also appended to a day-wise `.md` file in your chosen folder. If the app
crashes mid-dictation, a bounded PCM spool lets the next launch recover the
unfinished take. The floating pill shows the live state and a running timer.

## Models

All models download to `~/Library/Application Support/com.teletype.app/models/`
(macOS) and never leave your machine.

### Speech (dictation)

| Engine  | Models                                                        | Source                     |
|---------|---------------------------------------------------------------|----------------------------|
| Parakeet| TDT v3 (recommended), v3 compact, v3 high precision, v2 (English) | `ggml-org/parakeet-GGUF`  |
| Whisper | Large v3 Turbo, Large v3 Turbo (compressed), Small.en, Base.en, Base, Tiny | `ggerganov/whisper.cpp` |

### Polish / transforms (optional, download any)

Labels describe what each engine is best at (the S1-mini label is the
publisher's own; Qwen3 entries are Teletype's own catalog). Teletype is open
source and non-commercial: you may download and use these for personal use.
The links below go to the publishers.

| Label | Best for | Size | Download |
|-------|----------|------|----------|
| **S1-mini** by Superwhisper (recommended) | Small open cleanup model, happiest in English; pairs with Tone / Structure / Context styles. | ~484 MB | [Download](https://huggingface.co/superwhisper/s1-mini-GGUF/resolve/34add00a48a2e5d24e5a4ee5405a99620a3a240c/s1-mini-q4_k_m.gguf) · [license](https://huggingface.co/superwhisper/s1-mini-GGUF/resolve/34add00a48a2e5d24e5a4ee5405a99620a3a240c/LICENSE) |
| **SpeakoFlow Mini** by SpeakoFlow (default) | Purpose-built dictation cleanup: fixes grammar, spelling, fillers and spoken symbols; leaves correct text, names and numbers untouched. A cleanup model, not a rewriter. | ~834 MB | [Download](https://huggingface.co/SpeakoFlow/speakoflow-mini/resolve/main/SpeakoFlow-Mini-0.8B-Q8_0.gguf) · [license](https://huggingface.co/SpeakoFlow/speakoflow-mini/blob/main/LICENSE) |
| **Qwen3 1.7B "Fast"** | Quick local polish and short rewrites. | ~1.4 GB | [Hugging Face](https://huggingface.co/Qwen/Qwen3-1.7B-GGUF/resolve/main/qwen3-1.7b-q5_k_m.gguf) (also in-app) |
| **Qwen3 4B "Quality"** | Higher quality Professional / Prompt Engineer transforms. | ~2.6 GB | [Hugging Face](https://huggingface.co/Qwen/Qwen3-4B-GGUF/resolve/main/qwen3-4b-q4_k_m.gguf) (also in-app) |
| **Ollama** | Local or hosted Ollama models over an OpenAI-compatible API. | varies | [ollama.com](https://ollama.com) → `http://127.0.0.1:11434/v1` |
| **OpenAI-compatible keys** | Bring-your-own-key cloud polish, text only (OpenAI, OpenRouter, etc.). | none | e.g. [OpenAI keys](https://platform.openai.com/api-keys) |

S1-mini installs as `models/s1-mini.gguf` with SHA-256 verification (SpeakoFlow
Mini as `models/speakoflow-mini.gguf`). In-app: Models screen → Download.
Manual drop-in still works: put the file in
`~/Library/Application Support/com.teletype.app/models/`.

Apple's on-device foundation model is not wired up yet; it is the zero-download
polish tier planned under P1.4 in `docs/roadmap-macos.md`, so it is not offered
in the app today.

## Testing

```bash
cargo test              # tests across core, speech, and inference
cd ui && npm run typecheck
cd ui && npm test
```

Run `bash scripts/qa.sh --fast` before merging: it is the single-command gate
that covers the Rust checks, the UI typecheck and Vitest suite, and the repo
contracts.

To rebuild the local LLM server binary used for polish:

```bash
scripts/build-llama-server.sh
```

## Local MCP server

`cargo build -p teletype-mcp` builds a small Model Context Protocol server that
lets a local AI client read your history, insights and dictionary. It is
read-only, it makes no network call, and it never exposes audio. See
[docs/mcp-server.md](docs/mcp-server.md) for the tool list and client config.

## Status

- **macOS** — fully implemented: dictation, text injection, global hotkeys,
  tray, onboarding, insights, transcript archive, app icon, and crash recovery.
- **Windows** — the workspace compiles on a real Windows host (CI gate) and the
  shipped exe passes `--self-test`. Text injection (enigo/arboard), the typed
  AutoText `WH_KEYBOARD_LL` hook, the global hotkey and the tray all exist;
  UIA/OCR context reading is the remaining platform gap. No human has run a
  real dictation on a Windows desktop yet — see the evidence checklist in
  [docs/windows-from-mac.md](docs/windows-from-mac.md).
- **Linux** — not targeted.

## License

MIT
