PulseClick 1.9.1 fixes Personal rhythm failing to start when an overridden fixed-interval field contains a blank, decimal, negative or oversized value. Valid fixed intervals are retained; invalid unused drafts fall back to the previously saved interval. Fixed-rate mode still validates its interval normally.

Regression coverage exercises those values and an all-zero disabled interval in real native controls.

PulseClick 1.9 adds target-scaled personal rhythm.

- Set a personal average CPS independently from instantaneous Min/Max limits. Fresh settings default to 20 CPS.
- Adjust strength from 0% for equal intervals to 100% for full recorded relative variation.
- Review recorded pauses separately. Excluding them changes the model while keeping both raw recordings intact.
- Preview complete cycles, excluded pauses, limited intervals, adjusted holds and variation.
- Scale press durations with their correctly aligned following intervals. Holds remain cancellable, capped at 200 ms and budgeted to leave released time.
- Personal target scaling now supports ramp-up. Applying it preserves bounds and ramp settings instead of deriving a very low minimum from one long gap.
- Main Min/Max inputs disable when the personal model does not use them. Effective-rate text shows the target, including double-click pair rates.
- Compact Pattern settings and Personal tempo panes keep the tester at its existing size. A reentrant paint fix keeps controls themed during native printing and redraw. Keyboard navigation routes through the tester.
- Profile format 5 reads formats 1-4 and backs up a format-4 file before conversion. Existing personal profiles keep their tempo until target scaling is explicitly enabled.

Validated with model, mock-engine and native-control tests plus a local recording simulation. No real mouse input, in-game validation or human-equivalence validation was performed.

Open Show advanced > Rhythm settings / Tester > Personal tempo, enable Scale rhythm to a target CPS, review the target and pause settings, then select Use personal rhythm.
