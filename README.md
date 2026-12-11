# PulseClick

PulseClick is a small Windows auto clicker written in Rust. It supports keyboard and mouse hotkeys, clicking while a key is held, random click rates, speed ramps, and saved profiles.

## Install

[Download PulseClickSetup.exe](https://github.com/gmoddev/autoclicker/releases/latest/download/PulseClickSetup.exe), open it, and choose the options you want:

- **Start at sign-in:** launch quietly in the system tray when you sign in to Windows.
- **Hide when closed:** clicking X hides the window instead of exiting PulseClick.
- **Automatic updates:** download verified updates in the background and install them when you exit.

Setup installs for your Windows account without an administrator prompt. It adds a Start menu shortcut and an entry in Windows Installed apps. You can change these options later using **Settings**.

Close an older copy before installing. Your existing profiles carry over. Starting PulseClick, including at sign-in, never starts clicking on its own.

Prefer a portable copy? Download the [Windows x64 ZIP](https://github.com/gmoddev/autoclicker/releases/latest/download/PulseClick-Windows-x64.zip) and run PulseClick.exe. Automatic updates are available for installed copies.

## Use it

1. Set the interval and choose the mouse button and click type.
2. Click the hotkey button to assign a keyboard key or Mouse 1 through Mouse 5. Modifier keys can be combined with a key or mouse button.
3. Choose **Toggle on / off** or **Only while held**.
4. Use your hotkey to start. **F12 always stops** clicking, recording, playback, and key or position capture.

Mouse 3, the middle mouse button, is the default hotkey. The wheel's scrolling motion is not a held button. Physical hotkeys still reach the application you are using.

Use **Show advanced** at the bottom for random CPS, a configurable speed ramp, repeat limits, fixed positions, and click recording. **Hide advanced** collapses those controls while keeping their settings active. The compact view shows a summary of the advanced options in use.

**Random CPS** samples a new rate between your minimum and maximum for each click. It takes priority over the fixed interval. **Ramp up** starts at the configured CPS and reaches the target rate over the chosen duration. Each activation starts a fresh ramp.

CPS counts individual clicks in both click modes. Double-click mode groups consecutive clicks into pairs for the repeat counter. Three double-click cycles produce six clicks. The live CPS display measures emitted input; the application receiving it may register a different rate.

## Tray and closing behavior

The tray menu offers **Open PulseClick**, **Stop clicking**, **Settings**, and **Exit PulseClick**.

When hiding is enabled, X keeps PulseClick running. Hotkeys, recording, and clicking can continue while the window is hidden. Use **Exit PulseClick** to stop everything and quit. With hiding disabled, X stops the app and exits.

## Profiles and recordings

Create, duplicate, rename, and save profiles in the side panel. Each profile includes the hotkey, activation mode, speed, position, repeat limit, and recording. Valid edits save when you switch profiles or close normally.

**Record clicks** captures physical mouse clicks outside PulseClick after a one-second preparation period. It records positions, buttons, and timing. F12 finishes recording. Playback uses those recorded positions and delays. Its repeat count controls complete recording loops; an unchecked limit means it continues until stopped. Typing, dragging, and scrolling are not recorded.

Profiles and preferences are stored in `%LOCALAPPDATA%\PulseClick`. The installed executable is in `%LOCALAPPDATA%\Programs\PulseClick`. Uninstalling keeps your profiles and preferences, and removes the app's startup entry and shortcut.

## Updates

When enabled, PulseClick checks this repository at startup and every six hours. It downloads a newer stable release, verifies its SHA-256 digest and Windows executable format, and stages it locally. A brief helper applies the update after PulseClick exits. Updates do not restart the app or interrupt an active clicking session. A copy of the previous executable is kept beside the installed app.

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
