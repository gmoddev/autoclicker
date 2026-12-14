# PulseClick

PulseClick is a small Windows auto clicker written in Rust. It supports keyboard and mouse hotkeys, clicking while a key is held, random click rates, speed ramps, and saved profiles.

<p align="center">
  <img src="docs/images/PulseClick-Advanced.png" alt="PulseClick with Advanced settings open, showing random CPS, ramp controls, stop conditions, and profiles" width="840">
</p>

## Install

[Download PulseClickSetup.exe](https://github.com/gmoddev/autoclicker/releases/latest/download/PulseClickSetup.exe), open it, and choose the options you want:

- **Start at sign-in:** launch quietly in the system tray when you sign in to Windows.
- **Hide when closed:** clicking X hides the window instead of exiting PulseClick.
- **Automatic updates:** download verified updates in the background and install them when you exit.

Choose an installation scope in setup:

- **Just me:** leave **Install for all users** unchecked. Installs in `%LOCALAPPDATA%\qck\PulseClick` without an administrator prompt.
- **All users:** check **Install for all users**. Installs in `%ProgramFiles%\qck\PulseClick` with Windows administrator approval and a shared Start menu shortcut.

Setup shows the destination before installing and copies the application there as `PulseClick.exe`. The downloaded setup file is not the installed application. Download names such as `PulseClickSetup (2).exe` still open setup. For an all-users installation, approve Windows administrator access and keep the original setup window open. It waits for the installation result, verifies the installed file, and offers **Open PulseClick** from your normal account. If you manually ran setup as administrator, it offers **Finish** so you can open the app normally from the Start menu. Failures appear in the setup window and lifecycle log.

Startup, tray, update preferences, and profiles belong to your Windows account in either scope. You can change them later using **Settings**. Existing installations in `%LOCALAPPDATA%\Programs\PulseClick` move to the new per-user path when the updated application starts. Profiles stay in their existing data folder.

Close an older copy before installing. Your existing profiles carry over. Starting PulseClick, including at sign-in, never starts clicking on its own.

Prefer a portable copy? Download the [Windows x64 ZIP](https://github.com/gmoddev/autoclicker/releases/latest/download/PulseClick-Windows-x64.zip) and run PulseClick.exe. Automatic updates are available for installed copies.

## Use it

1. Set the interval and choose the mouse button and click type.
2. Click the hotkey button to assign a keyboard key or Mouse 1 through Mouse 5. Modifier keys can be combined with a key or mouse button.
3. Choose **Toggle on / off** or **Only while held**.
4. Use your hotkey to start. **F12 always stops** clicking, recording, playback, and key or position capture.

Mouse 3, the middle mouse button, is the default hotkey. The wheel's scrolling motion is not a held button. Physical hotkeys still reach the application you are using.

Use **Show advanced** at the bottom for random CPS, a configurable speed ramp, stop conditions, focus protection, fixed positions, and click recording. **Hide advanced** collapses those controls while keeping their settings active. Settings sits below the profile buttons. Random CPS disables the fixed interval fields. The effective rate display includes individual clicks and double-click pairs.

**Random CPS** samples a new rate between your minimum and maximum for each click. It takes priority over the fixed interval. **Ramp up** starts at the configured CPS and reaches the target rate over the chosen duration. Each activation starts a fresh ramp.

With **Random CPS** enabled, use **Timing pattern** in the Advanced sidebar:

| Pattern | Behavior |
| --- | --- |
| Independent randomness | A fresh uniform CPS sample for each click. |
| Correlated variation | Blends successive samples. Timing smoothness controls the blend. |
| Bell-shaped variation | Most intervals stay near the midpoint, with configurable jitter. |
| Drift and jitter | Separate short-term variation and gradual drift with a timescale in milliseconds. |
| Motor timing | Adds successive motor-delay differences to drift and jitter. |
| Personal rhythm | Resamples recorded click cycles, with an optional target average and adjustable rhythm strength. |

**Timing smoothness** applies only to Correlated variation and accepts 0–95%. Its default is 80%; 0% matches independent randomness. Open **Rhythm settings / Tester** for the other pattern controls, optional session slowdown, and minimum/maximum button hold duration. A hold range of 0–0 ms preserves immediate down/up clicks. Standard and legacy holds are capped at 200 ms and 80% of the incoming interval. Target-scaled Personal rhythm aligns each hold with its following interval, caps it at 200 ms and leaves at least 1 ms released. Cancellation interrupts the hold and attempts button release, including if Windows reports an input failure.

Min/Max remain bounds after ramp-up for the existing patterns. For target-scaled Personal rhythm, they apply only if **Apply main Min/Max limits** is enabled. Slowdown reduces speed over the configured duration; 0% disables it. Choosing **Use personal rhythm** preserves your existing Min/Max and ramp settings. Personal target scaling supports the ramp instead of replacing its timing. These settings save per profile and stay active when Advanced is hidden. Recorded playback retains its original timing.

The pattern option is informed by multilingual tapping research, but it is a synthetic timing model rather than measured human clicking. See [research, sources and configuration variables](docs/TimingResearch.md).

## Clicking tester

Open **Show advanced > Rhythm settings / Tester**. Opening the tester stops the clicker and suspends its activation hotkeys until the tester closes.

<p align="center">
  <img src="docs/images/ClickingTester.png" alt="PulseClick clicking tester with an empty test pad, separate training and validation controls, and rhythm settings" width="704">
</p>

1. Select **Record training** and click inside the pad at your comfortable pace. Select **Finish run**, or let the 30-second run finish.
2. Select **Record validation** and record a separate run. Each run needs at least 20 completed intervals, which requires 21 completed clicks.
3. Use **Compare runs** to compare generated personal intervals with the separate validation run.
4. Select **Use personal rhythm** to apply the recordings, or **Save settings** to keep settings and recordings without changing the selected pattern. **Close** discards this window's changes.

Open **Personal tempo** to enable **Scale rhythm to a target CPS**. Set the target average, such as **20 CPS**, and choose rhythm strength: **100%** preserves relative variation, **0%** gives equal intervals, and intermediate values reduce the spread. Individual gaps can be shorter or longer than the average implies. Narrow instantaneous limits necessarily change that rhythm.

**Include recorded pauses (scaled)** includes gaps of at least 500 ms in the model; when unchecked they are excluded from generation. The original recording is kept. The preview reports complete cycles, excluded pauses, limited intervals, adjusted holds and variation. The threshold is an explicit heuristic, not a fitted measure of human behavior. Main Min/Max inputs disable when the personal model does not use them. See [personal tempo behavior](docs/PersonalTempo.md).

Older format-4 personal profiles initially keep scaling off so playback does not unexpectedly speed up. Enable it deliberately, review the target and pause choice, then select **Use personal rhythm**. Fresh settings default to 20 CPS, 100% strength, pauses excluded and optional Min/Max limits off.

<p align="center">
  <img src="docs/images/PersonalTempo.png" alt="Personal tempo controls with a 20 CPS target, strength, pauses and optional rate limits; the recording shown is synthetic" width="704">
</p>

The tester shows measured CPS, interval count, mean interval, coefficient of variation, P50/P95 interval, lag-one correlation, and mean button hold time. It measures Windows message arrival with a monotonic clock, so message delivery and scheduling can affect the results. The initial click establishes the starting timestamp and is not an interval. F12, focus loss, lock, or sleep stops a run.

Only left clicks inside the pad are measured. No cursor positions, keyboard text, or other-application input are recorded by the tester. Saved training and validation runs stay in your local profile. **Clear recordings** removes both draft runs; select **Save settings** to keep that removal. Validation samples are never used to generate clicking. The comparison reports an empirical interval-distribution KS distance, without a significance test or a human-equivalence score. With target scaling enabled, the independent validation sequence is normalized to the same mean for a shape comparison. It does not measure game-registered CPS.

CPS counts individual clicks in both click modes. Double-click mode groups consecutive clicks into pairs for the repeat counter. Three double-click cycles produce six clicks. The live CPS display measures emitted input; the application receiving it may register a different rate.

## Stop conditions

Choose **Until stopped**, **After click cycles**, or **After duration**. Duration is in seconds, from 1 second to 24 hours, and includes the ramp. It applies to clicking and recording playback, including waits longer than the time limit. Held activation stops when you release the hotkey.

For focus protection, open the application you want to use, check **Stop when selected application loses focus**, click **Refresh**, and select it. Switch to that application and use your hotkey to start. Clicking stops if another application takes focus or the selected process exits. The executable is saved in the profile; each activation checks the current foreground process again. Multiple windows belonging to that process count as the same application.

For playback with focus protection, click **Play recording**, switch to the selected application, and use your hotkey. Playback uses recorded coordinates, so use a recording appropriate for that window and display arrangement.

Windows lock, sleep, and session disconnect always stop clicking and recording. Unlocking, waking, reconnecting, or returning to the selected application never resumes the old job. Release your hotkey and activate it again to start a new session. Monitoring failures prevent clicking and appear in the app status without a popup.

## Tray and closing behavior

The tray menu offers **Open PulseClick**, **Stop clicking**, **Settings**, and **Exit PulseClick**.

When hiding is enabled, X keeps PulseClick running. Hotkeys, recording, and clicking can continue while the window is hidden. Use **Exit PulseClick** to stop everything and quit. With hiding disabled, X stops the app and exits.

## Profiles and recordings

Create, duplicate, rename, and save profiles in the side panel. Each profile includes the hotkey, activation mode, speed, position, stop condition, focus target, and recording. Selecting a profile makes it active immediately; the active entry is marked. Valid edits save when you switch profiles or close normally.

**Record clicks** captures physical mouse clicks outside PulseClick after a one-second preparation period. It records positions, buttons, and timing. F12 finishes recording. Playback uses those recorded positions and delays. Its cycle limit counts complete recording loops; **Until stopped** continues until stopped. Typing, dragging, and scrolling are not recorded.

Profiles and preferences are stored in `%LOCALAPPDATA%\PulseClick`. Installed program files use the `qck\PulseClick` folder under the selected installation root. Uninstalling keeps your profiles and preferences and removes the installation's registration, shortcut, and your startup entry.

Version 1.6 reads existing profiles and saves an extended format. Before converting an older file, it keeps a `profiles-v1-backup.txt` copy in that folder. Older versions cannot read the new format.

Version 1.7 adds profile format 3 for timing pattern and smoothness. Version 1 and 2 profiles migrate with independent timing preserved; format 2 receives a `profiles-v2-backup.txt` copy before conversion.

Version 1.8 saves rhythm settings and both local tester runs in profile format 4. Formats 1–3 remain readable, with a versioned backup before conversion. Older app versions cannot read format 4. Existing profiles keep their timing mode, immediate button release, and no session slowdown.

Version 1.9 saves profile format 5. Formats 1–4 remain readable, and an original format-4 file is backed up as `profiles-v4-backup.txt` before conversion. Older versions cannot read format 5. Training and validation samples remain intact; existing personal profiles keep legacy tempo until target scaling is enabled.

## Performance

Input monitoring uses asynchronous Windows Raw Input instead of low-level global hooks. Click deadlines wait on a high-resolution timer and cancellation event without polling. Visible progress updates are limited to approximately four per second, and hidden progress does not redraw controls. Follow-cursor clicks do not inject cursor movement.

These changes remove avoidable work. They do not establish a Minecraft FPS improvement. Mock timing tests reached approximately 21.5 CPS after the ramp with a 20-23 CPS target and simulated input overhead. Game frame times and registered CPS have not been measured. See [performance checks](PERFORMANCE.md).

## Updates

When enabled, PulseClick checks this repository at startup and every six hours. It downloads a newer stable release, verifies its SHA-256 digest and Windows executable format, and stages it locally. A brief helper applies the update after PulseClick exits. Updates do not restart the app or interrupt an active clicking session. A copy of the previous executable is kept beside the installed app.

Per-user updates install automatically on exit. For an all-users installation, downloads remain automatic, but open **Settings > Install update** to approve replacement in Program Files. PulseClick does not open an administrator prompt during background checks or an ordinary exit. Pending updates remain available after reopening the app. The approved update step runs from the protected installation, independently verifies the published release, and writes the verified bytes into the installation folder.

Network or installation failures are written to `%LOCALAPPDATA%\PulseClick\lifecycle.log`. They do not open error dialogs or take focus from another application.

## Build

Requires Windows 10 version 1803 or newer, a Rust MSVC toolchain, and the Windows C++ build tools.

```powershell
python tools/Check.py
```

The check script uses Rust 1.98.0 and Python 3. It checks formatting, builds and runs tests on a private desktop, checks Clippy with documented exclusions for existing lint categories, and builds the release with one job. Set `CARGO_TARGET_DIR` to reuse a build cache. Add `--personal-data PATH` only to opt into read-only validation against a local profile file. See [validation notes](docs/TempoValidation.md).

The executable is `target\release\PulseClick.exe`. Running it as `PulseClickSetup.exe`, or with `--install`, opens setup. `--uninstall` opens the uninstaller. `--autostart` launches quietly in the tray.

Run `tools\Package.ps1` to produce the installer, portable executable, ZIP, and checksums in `artifacts`. Maintainers can use `-Publish` after committing and pushing the release tag. See [release notes](RELEASE_NOTES.md).

The installer and update design follows the same per-user approach used in [TaskMonitor](https://github.com/gmoddev/taskmonitor). Automated tests cover the click engine, input cancellation, profiles, installer file replacement, startup registration, shortcut creation, and update verification. Live application behavior can still depend on the receiving application's input handling.
