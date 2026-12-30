# Rustfin

**A native Rust desktop media player for Jellyfin.** The first target is Windows x64. Rustfin will connect directly to an existing Jellyfin server and use libmpv for video and audio playback.

**Project status** — Planning. There is no application build yet. No license has been selected.

## First playable milestone

Sign in to a standard Jellyfin server, browse an authorized library, play an episode, stop it and resume from the saved position. This must work with an ordinary user account and no extra server software.

## Desktop roadmap

| Phase | Estimated developer days | Exit test |
|---|---:|---|
| [0 · Native player foundation](docs/player-plan.md#phase-0) | 3–5 | A packaged development build opens a window, plays a local test clip and closes cleanly. |
| [1 · First Jellyfin stream](docs/player-plan.md#phase-1) | 5–8 | Sign in, select a video, play it, stop it and resume at the saved position on a stock server. |
| [2 · Home and library experience](docs/player-plan.md#phase-2) | 6–10 | A user can navigate a large movie and TV library without leaving the native interface. |
| [3 · Playback controls and queues](docs/player-plan.md#phase-3) | 5–8 | Watch consecutive episodes with keyboard, mouse or controller and return to the prior page in a window. |
| [4 · Audio, video and streaming compatibility](docs/player-plan.md#phase-4) | 7–12 | Play common direct-play and transcoded media with correct audio, subtitles and color. |
| [5 · Smart playback and preferences](docs/player-plan.md#phase-5) | 3–6 | Skip configured segments on the correct boundaries and control the player from native settings. |
| [6 · Additional Jellyfin media](docs/player-plan.md#phase-6) | 6–12 | Browse and play music, personal videos and live television where the server offers them. |
| [7 · Release and performance](docs/player-plan.md#phase-7) | 5–9 | Install and update a Windows x64 player independently of any optional backend. |

These are initial estimates for one experienced developer. Allow **8–13 days** for first playback with resume and **40–70 days** for the desktop pilot, before contingency, hardware availability and release review. Revisit estimates after the rendering prototype.

## Start here

1. [Player plan](docs/player-plan.md) — 18 implementation tasks, file boundaries and test cases.
2. [Architecture](docs/design.md) — playback, account isolation and server integration.
3. [Validation](docs/validation.md) — compatibility, performance, privacy and release criteria.
4. [Optional private requests](docs/optional-requests.md) — a separate server feature for households that want request-based libraries.

## First sprint

- **Day 1** — Create the Rust workspace, add CI and launch a windowed Home screen.
- **Days 2–3** — Embed libmpv, draw a playback overlay and test resizing, keyboard focus and teardown using synthetic media.
- **Days 4–5** — Verify hardware and software decoding, select the UI toolkit and start the Jellyfin login flow if the rendering checks pass.

## Optional server integration

The player will work without a request server. An optional companion can let users request titles, reuse existing files and manage private libraries. It has its own deployment, tests and release schedule. Normal browsing and playback never depend on it.

Rustfin is an independent project. [Jellyfin](https://jellyfin.org/) and [mpv](https://mpv.io/) are separate upstream projects.
