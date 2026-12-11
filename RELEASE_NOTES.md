PulseClick 1.6.1 fixes setup detection and adds a choice of installation scope.

- Fixed downloaded names such as `PulseClickSetup (2).exe` opening the app instead of setup. That bypassed installation and prevented automatic updates.
- Added **Install for all users**. Leave it unchecked for `%LOCALAPPDATA%\qck\PulseClick`, or check it for `%ProgramFiles%\qck\PulseClick` with administrator approval.
- Setup displays the destination and installs `PulseClick.exe` there. All-users setup finishes without launching the app with elevated privileges.
- Updated shortcuts, startup registration, uninstall registration, and updater targets for the new paths. Startup and preferences stay specific to your account.
- Existing per-user installations migrate from the older Programs folder when the updated app starts. Profiles are preserved.
- Per-user updates apply on exit. All-users updates download automatically and use **Settings > Install update** for administrator approval. Ordinary background checks and exits never request elevation.
- Pending updates survive reopening the app. Replacement verifies the image, preserves a backup, and handles a locked installed file without damaging it.

Validated with 42 offline tests, including duplicate download names, both path selections in the native installer, and verified update replacement with corrupted or locked files. Live administrator prompts are not exercised by the automated suite.

Download **PulseClickSetup.exe** to install or update, or use the portable ZIP. Close older copies before installing. Startup never starts clicking automatically.
