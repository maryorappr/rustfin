# Window toolkit prototypes

Two small players compare Slint and GPUI for issue #5. Each plays one local
video through libmpv with controls drawn over it. They are spikes, not product
code.

**Status:** Slint 1.19.1 is chosen. See
[Toolkit decision](../docs/design.md#toolkit-decision) for the reasons and known
limits. A few [manual tests](#remaining-manual-tests) remain.

## Comparison

- **Measured:** recorded on one Windows x64 computer with three monitors, one at
  120 DPI (125%) and two at 96 DPI (100%). Input, resizing and window moves were
  scripted.
- **Source only:** read from code or manifests, not tested.
- **Not checked:** no usable result yet.

| Check | Slint 1.19.1 | GPUI 0.3.0 |
| --- | --- | --- |
| Video path | **Source only.** mpv renders with OpenGL into the window, then Slint draws the controls | **Source only.** mpv renders each frame into CPU memory, then GPUI uploads it as an image |
| 1080p H.264 video with controls over it [1] | **Measured.** Pass | **Measured.** Pass |
| Sound and smoothness, judged by a person | **Not checked** | **Not checked** |
| Mouse click on Pause and Play | **Measured.** Pass | **Measured.** Pass |
| Wide, tall and small resize [2] | **Measured.** Pass | **Measured.** Pass |
| Enter fullscreen with the button, F and F11; leave with Escape | **Measured.** Pass, except for the window position below | **Measured.** Pass |
| Window position after using the fullscreen button [3] | **Measured.** Wrong in 2 of 4 runs; size correct | **Measured.** Correct in 4 of 4 runs |
| Scripted moves between 96 and 120 DPI monitors | **Measured.** Pass [6] | **Measured.** Pass [6] |
| Dragging between monitors by hand | **Not checked** | **Not checked** |
| Keyboard focus | **Measured.** Tab and Shift+Tab move, Space presses | **Measured.** Tab and Shift+Tab move, Space presses |
| Focus and button code | **Source only.** Standard `Button` widget | **Source only.** Roles, labels, focus borders and Tab handling written by hand |
| UI Automation, checked by script | **Measured.** Button names, roles and Invoke work; text is exposed | **Measured.** Button names, roles and Invoke work; both text elements have empty names because the prototype did not give them accessible names |
| Narrator or NVDA announcements, judged by a person | **Not checked** | **Not checked** |
| Playback CPU, median of three runs [4] | **Measured.** 5.31% of one core | **Measured.** 23.27% of one core |
| Peak working set, median of three runs [4] | **Measured.** 244.1 MB | **Measured.** 168.2 MB |
| Hardware decoding (`hwdec-current`) | **Measured.** `nvdec` | **Measured.** `d3d11va-copy` |
| GPU use | **Not checked** | **Not checked** |
| Broken file | **Measured.** Stays open, logs an error, closes with 0 | **Measured.** Stays open, logs an error, closes with 0 |
| Missing file | **Measured.** Exits 1 with a message | **Measured.** Exits 1 with a message |
| Normal close [5] | **Measured.** 20 of 20 exited 0 | **Measured.** 20 of 20 exited 0 |
| Release executable size, without libmpv | **Measured.** 30.5 MB | **Measured.** 42.5 MB |
| Portable folder on the development computer [7] | **Measured.** Pass | **Measured.** Pass |
| Portable folder size, with libmpv | **Measured.** 148.1 MB | **Measured.** 160.0 MB |
| Build with the GNU Rust toolchain | **Measured.** Plain `cargo build` works | **Measured.** Needs precompiled shaders and a target path without spaces |
| Installer and clean computer | **Not checked** | **Not checked** |
| Toolkit licence | **Source only.** Choice of GPL-3.0-only, Slint Royalty-free 2.0 or paid Slint Software 3.0 | **Source only.** Apache-2.0 |

Notes:

1. One generated clip: 1920x1080, 30 fps, H.264 video and AAC audio. It is local
   and untracked, so it is not in a fresh clone.
2. The video area was 1625x625, 650x1000 and 525x325 pixels at 120 DPI. The
   picture kept its shape and the controls stayed inside the window.
3. In both Slint failures the window had first opened on a 96 DPI side monitor.
   In both passes it had opened on the 120 DPI primary monitor. GPUI always
   opened on the primary monitor, so this is not a like-for-like comparison. The
   cause is unknown.
4. See [How CPU was measured](#how-cpu-was-measured).
5. Each toolkit was closed 10 times while playing, 5 while paused and 5 in
   fullscreen. All 20 normal closes per toolkit exited 0. These runs reported
   no hardware decoding. Every hardware-decoded CPU run also exited 0. Two
   separate Slint early-close runs were force-killed after 15 seconds: the close
   went to winit's hidden event window instead of the app window. Earlier GPUI
   exit codes of -1073741510 came from the test closing the console window
   instead of the app window.
6. After a round trip from 120 to 96 and back to 120 DPI, the video area changed
   from 1200x675 to 1203x683 in Slint and 1200x676 in GPUI.
7. One run per toolkit. See [Portable folder test](#portable-folder-test).

### How CPU was measured

Each prototype played the same clip three times at 1200x675 pixels on the same
120 DPI monitor. After a 5 second warm-up, a script measured the process's CPU
time over 30 seconds. The results are percentages of one core.

| Run | Slint | GPUI |
| --- | --- | --- |
| 1 | 5.62% | 23.27% |
| 2 | 4.69% | 24.01% |
| 3 | 5.31% | 19.79% |
| **Median** | **5.31%** | **23.27%** |

GPUI copies frames through CPU memory, while Slint renders with OpenGL. They also
used different decoders. This compares the prototypes as built, not the toolkits
in general. Only the player's own CPU time is counted, not GPU use or work done
by other Windows processes.

### Portable folder test

Each release executable was copied to its own folder with the same
`libmpv-2.dll` and nothing else. Each ran once with `PATH` limited to the Windows,
System32 and Windows PowerShell folders.

| File | Size in bytes |
| --- | --- |
| `slint-prototype.exe` | 30,533,929 |
| `gpui-prototype.exe` | 42,457,973 |
| `libmpv-2.dll` | 117,549,568 |

Both prototypes opened the 1080p clip and the picture changed between two
captures. Pause and Play worked through UI Automation. Both exited 0 after a
normal window close.

The import tables of both executables and `libmpv-2.dll` list only Windows system
DLLs and API sets, and all of them resolved on this computer. Import tables do
not show DLLs loaded while running, such as `libmpv-2.dll` itself or graphics
driver files.

This validates a portable folder on the development computer only. It does not
validate an installer or a clean computer. Sound and smoothness were not judged.

**Spike limitation:** The Slint prototype's [`mpv.rs`](slint/src/mpv.rs) passes
mpv a pointer to a stack-local GL resolver. mpv may keep it after
`create_renderer` returns. No later lookup was found in the mpv files checked,
but the real player must keep the resolver alive for the render context's lifetime.

## Licences

Slint's own README suggests GPLv3 for open-source applications and the
Royalty-free licence for closed-source desktop, mobile and web applications.
The Royalty-free licence requires either the `AboutSlint` widget in the
application or the Slint badge on a public webpage. It excludes embedded
systems. The paid licence needs a plan with enough seats.

**Open decision:** Rustfin has not selected a licence. The project owner must
choose Rustfin's licence and a compatible Slint option before distributing
binaries.

## Build

Start at the repository root in Windows PowerShell.

1. Build Slint. It needs Rust 1.95 or newer:

   ```powershell
   Push-Location prototypes\slint
   cargo build --release --locked
   Pop-Location
   ```

2. To run the comparison again, build GPUI too. Set the shader folder to an
   absolute path containing the 16 compiled `.cso` files. They are local and
   untracked. If the Windows SDK's `fxc.exe` is installed, leave out the
   `GPUI_SHADERS_DIR` line.

   ```powershell
   Push-Location prototypes\gpui
   $env:CARGO_TARGET_DIR = "$env:TEMP\rustfin-gpui-target"
   $env:GPUI_SHADERS_DIR = '<absolute path to compiled shaders>'
   cargo build --release --locked
   Remove-Item Env:CARGO_TARGET_DIR, Env:GPUI_SHADERS_DIR -ErrorAction SilentlyContinue
   Pop-Location
   ```

   If `%TEMP%` contains spaces, use another folder without spaces.

3. Put `libmpv-2.dll` beside each executable you built.

## Remaining manual tests

These need a person. Use an ordinary 1080p video with sound:

```powershell
$slint = 'prototypes\slint\target\release\slint-prototype.exe'
$video = '<path to the 1080p video>'
& $slint $video
```

1. Watch and listen. The video must play smoothly with clear sound.
2. Drag the window to a monitor with different scaling and back while playing.
   Check text size, sharpness, button positions and clicks on both monitors.
3. Turn on Narrator with Ctrl+Windows+Enter. Tab through the controls. Each
   button must announce its name and role and work with Space. Turn Narrator
   off with the same keys. Repeat with NVDA if it is installed. The scripted UI
   Automation checks do not replace this test.

Then update the comparison and the
[toolkit decision](../docs/design.md#toolkit-decision). GPU use, an installer and
a clean computer also remain unchecked. The portable folder test does not cover
them. Those need separate work.
