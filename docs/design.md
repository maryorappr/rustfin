# Rustfin architecture

[Roadmap](../README.md) · [Implementation tasks](player-plan.md) · [Validation](validation.md)

## Product decisions

- **Player first.** A clean installation needs a Jellyfin server URL and a member account. No admin rights on the server, custom plugins, media management suite or separate backend are required.
- **Native desktop UI.** Render Home, search, libraries, controls and preferences locally. Use the default browser for specialized web administration. Server-injected web themes and plugin scripts do not automatically run in native views.
- **Playback through libmpv.** Use the existing decoder and renderer ecosystem. Compare performance against a working 64-bit client before claiming a speed or memory improvement.
- **Windows first.** Isolate display, audio, credential vault and media key integrations. Additional platforms require their own packaging, testing and rendering support.
- **Optional features stay optional.** Compile and run the standard player with no request integration. Discover server capabilities and hide unsupported controls.

## Data flow

```text
Native UI ──> Application state ──> Jellyfin HTTP API and session events
                    │                         │
                    ├──> Account cache        └──> Authorized media source
                    │                                     │
                    └──> Playback controller ─────────> libmpv
                                  ▲                       │
                                  └── events and timing ──┘
```

Jellyfin controls library visibility, account permissions, watched state, playback progress, media sources and transcoding. The player owns navigation, rendering, input, local preferences and playback orchestration. Send progress through the Jellyfin session that launched the item.

## Workspace boundaries

| Planned path | Responsibility |
|---|---|
| `crates/rustfin/src/ui/` | Views, navigation, keyboard focus, responsive layouts, artwork and accessibility |
| `crates/rustfin/src/server/` | Typed API calls, capability discovery, sessions, WebSocket events and reconnect |
| `crates/rustfin/src/player/` | libmpv integration, source selection, tracks, progress, media segments and queue |
| `crates/rustfin/src/window.rs` and `input.rs` | Window restoration, fullscreen, shortcuts and OS integration |
| `crates/rustfin/tests/` | Isolated account, protocol, UI state and playback scenarios |

Use one application crate initially. Split a module into another crate only where portability, reuse or a build boundary justifies it. Toolkit choice remains open until phase 0. Keep unsafe native calls behind a narrow adapter with documented ownership and teardown.

## Session and playback lifecycle

1. **Connect.** Validate the supplied server URL, preserve its base path and discover supported features. Require explicit consent before using unencrypted connections. Never silently disable certificate checks.
2. **Browse.** Key cached items by server identity, user ID and item ID. Page large results, prioritize visible images and cancel stale searches. On a user switch, terminate playback and clear visible data before fetching the next library.
3. **Negotiate.** Obtain playback information with the user's session and a truthful capability profile. Prefer compatible direct play, then remux, then transcoding. Validate stream destinations and limit credentials to the intended server. Keep expiring URLs out of permanent storage.
4. **Play.** Drive the UI from ordered playback events. Associate asynchronous results with a session generation so a previous item's callbacks cannot change the next item. Handle track changes, buffering and seek recovery without blocking the UI.
5. **Stop.** Send one final progress report, release transcode and live resources, detach callbacks and release the render surface. Return to the prior view and restore the window. A new app launch always starts on Home.

## Preferences and accessibility

Keep appearance and input preferences on the device. Scope playback and language choices by account. Favor the server's watched state across devices. Provide keyboard navigation, visible focus, accessible labels, scalable type, reduced motion and caption controls. Expose useful failure reasons and an explicit retry action.

## Public repository rules

Use synthetic fixtures and placeholder configuration. Never commit server addresses, library paths, account identifiers, tokens, database exports, personal media inventories, private screenshots, crash dumps or unreviewed logs. Keep test credentials outside tracked files. Review dependency licenses and the project's license before distributing binaries.
