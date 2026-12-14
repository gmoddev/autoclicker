# Personal tempo validation

Checked locally on Windows, December 14, 2026, with Rust 1.98.0 and one-job incremental builds. The NativeAppKit design guide informed the controls and quiet workflow; this change does not migrate the existing application's native shell.

- 70 offline tests passed. They include model normalization, limits, pauses, holds, ramp/slowdown, profile migration, native controls, input cancellation, installer and update parsing behavior.
- The separately opted-in local recording test passed. It checks 100,000 simulated intervals, requested rate, hold ordering and unchanged source bytes. The recording is private and is not included in source or packages.
- A 20 CPS mock-engine test includes a 30 ms held-button period and 2 ms delivery overhead. It measured approximately 20 individual CPS, including in double-click mode. This is emitted timing at a mock sink, not game-registered input.
- Native tester checks cover pane visibility, preservation of draft values and both runs, valid target preview, invalid target rejection, optional incompatible bounds, save/cancel behavior and successful apply. A pixel check verifies dark background and actual owner-drawn button fill after reentrant printing. Screenshots use synthetic fixtures, without the cursor.
- Formatting passed. Clippy passed with warnings denied after excluding nine existing lint categories: manual_find, needless_borrows_for_generic_args, needless_borrow, upper_case_acronyms, manual_dangling_ptr, never_loop, too_many_arguments, field_reassign_with_default and cloned_ref_to_slice_refs. Unmodified lifecycle, ABI and older test code prevent a fully strict baseline run; those unrelated modules were not rewritten.
- The release build passed. Packaging runs the offline check workflow before creating the executable, setup image, portable ZIP and checksums.

Two network tests remain intentionally ignored. The personal-data test is ignored in the ordinary suite and run only through the explicit local-data option. No tests install software, trigger updates, take foreground focus or send real mouse input. Installation and update controllers were not changed by this feature.

Actual game input acceptance, physiological realism at a faster tempo, anti-cheat behavior, physical mixed-DPI moves and long-duration game performance were not validated. The finite model has an exact calibrated mean; finite random sequences and operating-system scheduling introduce rate variation.
