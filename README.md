<p align="center"><img src="docs/design/icons/png/uniclip-256.png" width="128" alt="UniClip icon"></p>

# UniClip

**Self-hosted, cross-platform game clipping.** Capture, trim, store and share game clips with no ads, no feed and no social features. Your clips stay on your PC or your own server.

> **Status: planning.** There is no working code yet. The plan, feature list and UI design are in [docs/](docs/).

## Goals

- **Light in the background:** under 200 MB of RAM in total while idle with the replay buffer running.
- **Barely touches your game:** average FPS and 1% lows within about 3% of playing with no capture.
- **Works without a server:** the desktop app clips, trims, compresses and sends to Discord on its own. The self-hosted server adds a shared library and a web viewer.
- **Windows first.** Linux and macOS come later.

## Docs

- [Roadmap](docs/ROADMAP.md): phases, stack and open decisions
- [Feature list](docs/FEATURES.md): what UniClip does, by phase
- [UX spec](docs/design/UniClip-UX-spec.md): screens, themes and icons
- [Icons](docs/design/icons/) and [mockup source](docs/design/mockup-source/)

## Layout

| Folder | What goes there |
|---|---|
| `desktop/` | Desktop app: Tauri 2 (Rust) with a TypeScript UI, and the Rust capture engine |
| `server/` | Optional self-hosted server: Go, SQLite, FFmpeg |
| `docs/` | Planning docs and design files |

## License

- `server/` is licensed under [AGPL-3.0](server/LICENSE): if you run a modified UniClip server for other people, you share your changes.
- Everything else (the desktop app, docs and design files) is licensed under [GPL-3.0](LICENSE).
