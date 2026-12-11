PulseClick 1.6 improves input monitoring and adds controls for stopping a session.

- Replaced low-level global input hooks with asynchronous Windows Raw Input.
- Removed polling from click waits and skipped progress redraws while hidden.
- Refined the compact dark interface, moved Settings below Profiles, and added the pulse-ring mouse icon to the executable, windows, and tray.
- Added automatic stops for Windows lock, sleep, and session disconnect. Sessions require fresh activation after returning.
- Added optional focus protection for a selected application and duration limits for clicking and recording playback.
- Disabled fixed interval fields during Random CPS, clarified double-click rates, corrected activation text, and marked the active profile.
- Preserved existing profiles, with a backup before saving the extended format.

Validated with 39 offline tests, native offscreen layout checks, and mock timing tests. A 20-23 CPS target reached approximately 21.5 CPS after ramp-up with simulated input overhead. Minecraft frame times were not measured, so this release does not claim a confirmed in-game FPS improvement.

Download **PulseClickSetup.exe** to install or update, or use the portable ZIP. Close older copies before installing. Startup never starts clicking automatically.
