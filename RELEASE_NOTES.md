PulseClick 1.8 adds timing models and a local clicking tester.

- Choose Bell-shaped variation, Drift and jitter, Motor timing, or Personal rhythm alongside the existing Independent and Correlated modes.
- Open Show advanced > Rhythm settings / Tester to configure jitter, drift, its timescale, motor variation, hold durations and optional session slowdown.
- Measure your clicking in a dedicated pad. The tester reports CPS, interval count, mean interval, variation, P50/P95, lag-one correlation and mean hold time.
- Record separate training and validation runs, compare their interval distributions, and apply Personal rhythm. Generation uses short sequences from training only. Recordings stay local and save only when requested.
- Opening the tester stops clicking and suspends activation hotkeys. F12, focus loss, lock and sleep finish a recording run. Closing the tester discards its draft changes.
- Nonzero button holds release on cancellation and attempt release after input delivery errors. Holds are capped below the click interval. Existing profiles retain immediate down/up clicks and no session slowdown.
- Profile format 4 retains older settings and creates a versioned backup before migration. New settings remain active when Advanced is hidden. Recording playback keeps its original timing.

Validated with 60 offline tests covering pattern bounds, serial dependence, held-out data separation, slowdown, measurement calculations, hold release and cancellation, profile migration, native controls, installer behavior and update verification. No in-game or human-equivalence validation was performed. The tester's comparison checks interval distributions, not anti-cheat effectiveness or a claim that generated input is human.

Read the [research and configuration notes](https://github.com/gmoddev/autoclicker/blob/main/docs/TimingResearch.md).

Download **PulseClickSetup.exe** to install or update, or use the portable ZIP. Close older copies before installing. Startup never starts clicking automatically.
