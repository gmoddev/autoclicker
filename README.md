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

With **Random CPS** enabled, use **Timing pattern** in the Advanced sidebar to choose **Independent randomness** or **Correlated variation**. Correlated variation blends each new sample with the preceding sample. **Timing smoothness** accepts 0–95%; higher values make changes more gradual and concentrate rates closer to the midpoint. The default is 80%, and 0% matches independent randomness. Min/Max remain the target bounds, while ramp-up can start below them. These settings are saved per profile and stay active when Advanced is hidden.

The pattern option is informed by multilingual tapping research, but it is a synthetic timing model rather than measured human clicking. See [research, sources and configuration variables](docs/TimingResearch.md).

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
cargo test --locked -j 1
cargo build --locked --release -j 1
```

The executable is `target\release\PulseClick.exe`. Running it as `PulseClickSetup.exe`, or with `--install`, opens setup. `--uninstall` opens the uninstaller. `--autostart` launches quietly in the tray.

Run `tools\Package.ps1` to produce the installer, portable executable, ZIP, and checksums in `artifacts`. Maintainers can use `-Publish` after committing and pushing the release tag. See [release notes](RELEASE_NOTES.md).

The installer and update design follows the same per-user approach used in [TaskMonitor](https://github.com/gmoddev/taskmonitor). Automated tests cover the click engine, input cancellation, profiles, installer file replacement, startup registration, shortcut creation, and update verification. Live application behavior can still depend on the receiving application's input handling.
