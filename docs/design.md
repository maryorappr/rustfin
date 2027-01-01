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

Use one application crate initially. Split a module into another crate only where portability, reuse or a build boundary justifies it. The UI toolkit is Slint, as explained in [Toolkit decision](#toolkit-decision). Keep unsafe native calls behind a narrow adapter with documented ownership and teardown.

## Toolkit decision

**Rustfin will use Slint 1.19.1 for its native UI.** It was compared with GPUI 0.3.0 using two small libmpv players on one Windows x64 computer. The [prototype notes](../prototypes/README.md) hold the full comparison.

### Reasons

- **Less CPU time in our prototypes.** Playing the same 1080p H.264 clip, Slint used a median of 5.31% of one core and GPUI used 23.27%. The prototypes used different render paths and video decoders, so this compares them as built, not the toolkits in general.
- **Direct video path.** mpv renders with OpenGL into the Slint window. The GPUI prototype copies each frame through CPU memory.
- **Less accessibility code.** Slint's standard button handles focus and exposes its name and role. Its text is exposed too. In the GPUI prototype this code is written by hand. Its two text elements have empty names because the prototype did not give them accessible names; this may not be a GPUI limit.
- **Simpler build.** Slint builds with plain `cargo build` on the GNU Rust toolchain. GPUI needs precompiled shaders and a target path without spaces.

Both prototypes passed the scripted playback, mouse, keyboard, resize, monitor move, file error and closing checks. The dedicated close runs reported no hardware decoding.

Both also ran from a portable folder holding only the executable and `libmpv-2.dll`, with `PATH` limited to Windows folders. This was on the development computer, so it does not validate an installer or a clean computer. See [Portable folder test](../prototypes/README.md#portable-folder-test).

Automated UI Automation checks cover screen reader support only in part. They show what each prototype exposes, not what Narrator or NVDA announces. A person still needs to test that.

### Known limits

- **Window position after fullscreen.** After using the fullscreen button and then Escape, the Slint window came back at the right size but the wrong position in 2 of 4 runs. An earlier UI Automation press of the same button restored the position in both failing runs, so the fault is intermittent. In both failures the window had first opened on a 96 DPI side monitor. In both passes it had opened on the 120 DPI primary monitor. The cause is unknown. Rustfin's current window code also uses winit, so check this when building the real UI.
- **Memory.** Slint's median peak working set was 244.1 MB, compared with 168.2 MB for GPUI.
- **Licence.** Slint offers GPL-3.0-only, Royalty-free 2.0 or a paid licence. Rustfin has no licence yet. **This is an open decision for the project owner.** Settle both before distributing binaries.

### Not checked

- Narrator or NVDA announcements, judged by a person
- Sound and smoothness, judged by a person
- Dragging the window between monitors by hand
- GPU use
- An installer or a clean computer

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
