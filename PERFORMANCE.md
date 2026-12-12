# Performance investigation for 1.6

The reported symptom was lag while playing Minecraft. A passive two-second CPU sample of the running older PulseClick process showed no measurable CPU usage. This short idle sample cannot establish the cause of game lag. No game FPS or frame-time capture was performed.

Source inspection and native offscreen tests identified avoidable work:

| Path | Previous behavior | Version 1.6 |
| --- | --- | --- |
| Input monitoring | Low-level global hooks | Asynchronous Raw Input on a hidden window |
| Main housekeeping | 10 ms timer | 250 ms timer with coalesced input notifications |
| Click cancellation | Cancellation checked every 10 ms | Wait on cancellation event and click timer together |
| Hidden progress | 100 text rewrites for 100 simulated updates | Zero text rewrites in the same check |
| Visible progress | Updated with engine progress | Approximately four updates per second |

Synthesized packets are tagged and excluded from hotkey and recording handling. Mouse movement packets do not enter the main UI queue. Physical hotkeys still reach the foreground application.

## Validation

- The screenshot configuration, with random 20-23 CPS, a one-second ramp from 15 CPS, and double-click mode, reached about 21.5 emitted clicks per second after the ramp in a mock input sink with 3 ms simulated input overhead.
- A fixed 50 CPS test with 5 ms simulated input overhead reached approximately 50 CPS.
- Cancellation interrupts a long timer wait within the test's 100 ms bound, without waiting for a blocked input callback.
- Duration tests stop a one-hour click interval and a 60-second playback delay after a one-second limit without emitting a click.
- Focus-policy tests check permission again after waiting and before every input operation, for clicking and playback.
- Isolated lock, sleep, disconnect, and focus notifications invalidate the old job. Resume events cannot rearm it. Tests do not lock or suspend the computer.
- A native smoke test starts and closes the hidden Raw Input, foreground event, and Windows session monitor without activating a window or injecting input.
- Native GUI tests render both views offscreen and verify profile retention, hotkey activation, interval disabling, effective double-click rates, and stop conditions.

These checks exercise scheduling and emitted-input accounting, not Minecraft's input processing. A future in-game comparison should hold game settings, scene, target CPS, and background activity constant and compare frame times with PulseClick stopped and active. A game-specific improvement remains unverified.

## Timing models and tester in 1.8

The additional generators perform bounded work with no per-click allocation, background sampling thread or busy wait. Drift uses a wall-clock timescale. Personal rhythm indexes stored blocks in constant time, without scanning the recording on each click. Nonzero holds use the existing cancellation condition variable and can overshoot their requested duration under OS scheduling load. Late click deadlines follow the existing skip-ahead policy rather than sending a catch-up burst.

The tester updates summary statistics every 100 ms only during an explicitly started run. Percentiles sort a copy of at most 10000 intervals; the window's lifetime is separate from the click engine and its activation hotkeys are suspended. Comparison runs only when requested. Opening it stops clicking. Timing statistics are local message-arrival measurements, not device timestamps or in-game CPS measurements.
