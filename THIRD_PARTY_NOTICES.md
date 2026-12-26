# Third-party notices

Berlivo is an independent, clean-room Rust application. It studies and follows
the behaviour of **Hex** by Anomaly, which is MIT licensed:

- Hex: <https://github.com/anomalyco/hex>
- Copyright (c) Anomaly and Hex contributors
- License: MIT

The following Berlivo rules are behaviour-compatible adaptations of Hex's
open-source cleanup modules (see `crates/berlivo-core/src/cleanup.rs`):

- Labs › Spoken formatting (`src/dictation/spoken_formatting.rs`)
- Labs › Spoken symbols (`src/dictation/spoken_symbols.rs`)
- Labs › Remove filler words (`src/dictation/filler_words.rs`)
- Labs › Signature (`src/dictation/signature.rs`)
- Labs › Clipboard phrase (`src/dictation/clipboard_phrase.rs`)
- Labs › Dictation style and Tech terms (`src/dictation/style.rs`, `src/dictation/tech_words.rs`, simplified)
- Output replacement precedence and Vocabulary spellings behaviour

Hex's design and feature set were used as the parity target, as documented in
`docs/hex-feature-inventory.md` and `docs/parity-checklist.md`. No Hex binary,
model weights, private transcripts or audio are bundled or copied into this
repository.

## Services

Berlivo calls third-party APIs with the user's own keys. Their terms and
privacy policies apply to audio and text sent to them:

- Groq API (`whisper-large-v3-turbo`, `whisper-large-v3`, `openai/gpt-oss-20b`)
- Google Gemini API (`gemini-transcribe-1`, `gemini-3.5-transcribe`, `gemini-3.5-flash-lite`)

## Typefaces

Berlivo embeds the following SIL Open Font License 1.1 typefaces under
`apps/berlivo-app/assets/fonts/` (licence texts ship alongside the font files):

- **Space Grotesk** (Regular, Medium, Bold) by Florian Karsten, based on Space
  Mono by Colophon Foundry — <https://github.com/floriankarsten/space-grotesk>
  — SIL Open Font License 1.1.
- **Space Mono** (Regular, Bold) by Colophon Foundry for Google Fonts —
  <https://github.com/googlefonts/spacemono> — SIL Open Font License 1.1.

## Icons

Interface icons are **Lucide** (ISC License), Copyright (c) Lucide Icons and
Contributors — <https://github.com/lucide-icons/lucide>. The SVG sources and
licence text ship under `apps/berlivo-app/assets/icons/lucide/`.

## Rust crates

Berlivo is built on open-source crates from crates.io (MIT / Apache-2.0),
including eframe/egui, cpal, arboard, reqwest, serde, clap, hound, regex, image,
tiny_http, tray-icon, sha2, semver and windows. Windows resources (icon and
version metadata) are compiled at build time by **winresource** (MIT,
<https://github.com/BenjaminRi/winresource>), with toml/toml_writer/
serde_spanned/winnow as build-time dependencies. Their licenses are available
in their respective packages and `cargo metadata` / `cargo audit` output.

Screen-reader accessibility is provided through egui's optional **AccessKit**
integration, enabled by the `accesskit` feature of eframe 0.31.1:

- **accesskit** 0.17.1 — MIT OR Apache-2.0 — <https://github.com/AccessKit/accesskit>
- **accesskit_consumer** 0.26.0 — MIT OR Apache-2.0
- **accesskit_windows** 0.24.1 — MIT OR Apache-2.0
- **accesskit_winit** 0.23.1 — Apache-2.0
- with **paste** 1.0.15 (MIT OR Apache-2.0, proc-macro, unmaintained RustSec warning) and **immutable-chunkmap** 2.1.8 (MIT OR Apache-2.0) as transitive dependencies.

The full resolved inventory is `Cargo.lock` (564 packages at v0.5.1-era lock);
`docs/security.md` records the dependency/security audit.
