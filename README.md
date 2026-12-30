<div align="center">

<img src="assets/icon.png" width="96" alt="">

# Dictado

**Hold Ctrl+Win, talk, let go. Your words are at the cursor.**

Tiny offline dictation for Windows, powered by Telegram's [TinyASR](https://github.com/dkaraush/tinyasr).

[**Download for Windows**](https://github.com/lbromon/dictado/releases/latest/download/Dictado-windows-x64.zip) · [How it works](#how-it-works) · [Build it](#build-it-yourself)

<img src="assets/overlay.png" width="640" alt="The words appear above a sound wave while you talk">

</div>

- **Private.** Speech is recognized on your PC. No account, no cloud, no telemetry. The only thing it ever goes online for is a language you ask it to add.
- **Fast.** It recognizes while you talk, so the text is there about half a second after you let go.
- **Small.** A 1.8 MB program plus its models: a 70 MB download, about 135 MB of memory, no CPU use while idle. No Electron, no Python, no GPU.
- **In any text box.** Browser, chat, editor: it pastes where your cursor is and gives your clipboard its text back.
- **Many languages.** English, Spanish, German, French, Italian and Portuguese included; more than 70 to choose from. It works out which of yours you are speaking.

## Install

1. [Download the ZIP](https://github.com/lbromon/dictado/releases/latest/download/Dictado-windows-x64.zip) and extract it to a folder you will keep, such as `Documents\Dictado`.
2. Open `Dictado.exe`.
3. To have it always ready, turn on **Settings → Start with Windows**.

It needs 64-bit Windows 10 or 11 and a microphone. It does not need administrator rights.

> [!NOTE]
> The ZIP is built [by GitHub from this source](.github/workflows/release.yml). It is not code-signed, so Windows may show a "Windows protected your PC" notice the first time. You can also [build it yourself](#build-it-yourself).

To uninstall, turn off **Start with Windows**, quit Dictado from its tray icon and delete the folder. Your history and settings are in there too.

## Use

| Keys | |
|---|---|
| **Ctrl+Win**, held | Talk while you hold them, let go to write |
| **Ctrl+Win+Space** | Hands-free: talk, then press the same again to write |
| **Esc** | Discard what you are saying |

It is the left Ctrl. Punctuation, capital letters and paragraphs come by themselves.

<div align="center">
<img src="assets/window.png" width="760" alt="The window: history on the left, settings on the right">
</div>

Click the tray icon, or open Dictado again, for the window: a searchable **history** of what you dictated, and a few **settings**. There you choose the languages you speak and download or delete voice models. Right-click the icon to fix the language you are speaking now, or leave it detecting. The interface is in 12 languages.

## What is TinyASR?

[TinyASR](https://github.com/dkaraush/tinyasr) is the open-source speech recognition library and model collection published by Telegram. Its models are Zipformers, a compact neural network design for speech, with their weights squeezed to 4 bits. Each is a 30–40 MB download that covers one or several languages, and it runs faster than real time on an ordinary processor.

According to [its own benchmark](https://dkaraush.github.io/tinyasr/benchmark.html), it gets 7.8 % of the words wrong in English and 5.7 % in Spanish on the FLEURS test set (lower is better).

The library and models are Telegram's work. Dictado is an independent project, not affiliated with or endorsed by Telegram.

## How it works

```mermaid
flowchart LR
    K[Ctrl+Win] --> M[Microphone]
    M --> L[Which language?<br>tinylid]
    L --> Z[Live recognition<br>TinyASR]
    Z --> O[Words above the wave]
    Z --> P[Paste at the cursor]
    Z --> H[(Local history)]
```

One Rust program, a few threads, and the Windows API called directly. There is no UI framework: the window and the wave are drawn with GDI+, which every Windows has.

- **Nothing waits for the end.** Audio goes to the recognizer as it arrives. Letting go only leaves the last bit to finish.
- **The language is decided early,** from the first second and a half of speech, and only among the ones you chose.
- **Only the models you need are loaded,** and they are locked in memory, so the first dictation after a long pause is as quick as the rest.
- **Downloads are verified** against the SHA-256 of the official files, at a fixed revision.

| File | |
|---|---|
| `src/hotkey.rs` | The shortcuts, as a small state machine with tests |
| `src/audio.rs` | Microphone |
| `src/engine.rs` | Language detection and recognition |
| `src/paste.rs` | Writing at the cursor |
| `src/overlay.rs`, `src/panel.rs`, `src/gfx.rs` | The wave, the window, and the drawing they share |
| `src/models.rs`, `src/packs.rs` | Voice models: list, download, delete |
| `src/history.rs`, `src/settings.rs` | Plain text files beside the program |
| `src/words.rs` | The interface in 12 languages |
| `vendor/tinyasr` | TinyASR's source, unmodified |

### Measured

On an Intel N100, a low-power 4-core processor, with the build in the release:

| | |
|---|---|
| Text ready after you stop talking | 0.46 s on average, 1.04 s at worst |
| Words wrong (30 recordings in English, Spanish and German) | 8.1 % |
| Language mistaken | 0 of 30 |
| Processor while talking | 17–24 % |
| Memory | about 135 MB with both included models |

That is a small test on one PC: expect other numbers with your voice and microphone.

## Build it yourself

You need [Rust](https://rustup.rs). It uses the GNU toolchain, so Visual Studio is not necessary.

```powershell
git clone https://github.com/lbromon/dictado
cd dictado
powershell -ExecutionPolicy Bypass -File package.ps1
```

`package.ps1` builds the program, downloads the official models, checks them and leaves everything in `dist\Dictado`. Then `install.ps1` copies it to `app`, adds it to the Start menu and opens it.

| | |
|---|---|
| Unit tests | `cargo test --release` |
| Whole program, with a recording | `tests\e2e.ps1 -Wav voice.wav -Seconds 5` (16 kHz, mono, 16-bit) |
| Speed and accuracy on files | `dist\Dictado\Dictado.exe --bench a.wav b.wav` |

## Good to know

- Names and rare words can come out wrong. It writes what it hears and does not rewrite your sentences.
- It cannot type into programs running as administrator, unless it runs as administrator too.
- History is a plain text file, not encrypted. You can turn it off or delete it in Settings.

## License

[Apache 2.0](LICENSE): use it, change it, share it. TinyASR is also Apache 2.0; the other components are listed in [NOTICE](NOTICE). Issues and pull requests are welcome.
