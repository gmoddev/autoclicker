# Personal tempo

Personal rhythm separates an average speed target from the measured pattern. Fresh settings use 20 CPS, 100% strength, recorded pauses excluded and optional Min/Max limits off. Existing personal profiles keep legacy playback until target scaling is explicitly enabled.

## Model and pause policy

The tester stores the interval before each click and that click's press duration. The derived model pairs `Hold[i]` with `Interval[i+1]`, the time available after the same click. The unmatched first interval and final hold are not invented, producing one fewer complete cycle than recorded intervals before pause filtering.

If pauses are excluded, complete cycles with a following interval of at least 500 ms are skipped in the model. Original Training and Validation arrays are never filtered or rewritten. The threshold is an explicit engineering heuristic. Including pauses scales them with the sequence and includes them in the target average.

For retained intervals D, target T and strength S in [0,1]:

```
R[i] = (D[i] / mean(D)) ^ S
Normalized[i] = R[i] / mean(R)
TargetMeanMs = 1000 / T
Interval[i] = Normalized[i] * TargetMeanMs
```

At 100% strength this preserves relative variation and interval ratios for the retained sequence. At 0% intervals are constant. Intermediate strengths deliberately compress the spread; they are not fitted models of human behavior at higher speeds.

The engine keeps an absolute interval range of 1 ms to 24 hours. Optional Min/Max limits require the target to fit their range. A scalar calibration solves the mean after clipping with 48 bisection steps. At a boundary target, the distribution can collapse to a constant. The preview reports intervals hitting limits. Arbitrarily narrow limits cannot preserve wide variation.

Cycles are prepared once per job. The sampler uses circular blocks of up to eight cycles, preserving order inside each block. Joins and wrapping create synthetic transitions. Block length is an engineering choice; this model does not preserve all longer-term ordering or infer fatigue. Validation never enters the generator.

## Holds and changing speed

Each cycle retains its press duration as a proportion of its following interval. One-interval lookahead prepares the next delay and budgets the current click's hold against that same following delay, including at block joins. Holds have a 200 ms cap and leave at least 1 ms released. The preview counts steady-target hold adjustments; additional adjustments can occur during ramp or slowdown.

Ramp changes the average from Start CPS to Personal target CPS. Lookahead evaluates the rate at the predicted next click time and caches its interval, keeping the hold within the same budget. Actual scheduling can differ. Slowdown reduces the average over its configured duration; optional Min/Max can constrain it after ramp-up.

The worker retains absolute deadlines, cancellation and release-on-stop behavior. Twenty CPS means individual clicks, including in double-click mode, where it corresponds to 10 two-click cycles per second. Finite random blocks and an overloaded receiving application can show different rates. Requested, emitted and game-registered CPS are distinct.

## Comparison and compatibility

With scaling off, comparison retains the raw-interval distribution check. With scaling on, generated intervals are compared with an independently tempo-normalized validation sequence that retains its full relative variation and the same pause policy. Validation is not pooled into training. KS distance remains descriptive because the sequences have dependence; there is no significance test or human-equivalence result.

Profile format 5 stores `PersonalScale`, `PersonalTargetCps`, `PersonalStrength`, `PersonalIncludePauses` and `PersonalBounds` in the rhythm settings. Ranges are 0.01–1000 CPS and 0–100% strength. Malformed new values are rejected.

Older format-4 settings load with scaling off, so legacy playback still includes the raw intervals and applies its original bounds. Newly available scaling options default to pauses excluded and optional limits off; those choices take effect only after scaling is enabled. The original file receives a non-overwriting `profiles-v4-backup.txt` before conversion. Older apps reject format 5 instead of ignoring a target and playing another tempo. Save/apply retains both original sample arrays. **Use personal rhythm** preserves main bounds and ramp settings. Format 5 rejects missing tempo fields rather than silently reverting to another mode.

## Validation

Tests cover model means, interval ratios, strength endpoints, pause filtering, absent usable cycles, bound calibration, aligned holds across block joins and ramp changes, slowdown, session reset, held-out separation, legacy decoding, malformed settings, profile migration, native controls and reentrant painting. The mock engine measures individual clicks with simulated hold and input overhead. No test sends mouse input to the user's desktop.

The opt-in `LocalRecordingAtTwentyCps` test reads `PULSECLICK_RHYTHM_DATA`, checking the actual derived model and 100,000 simulated intervals without editing that file. No personal recording is shipped. Synthetic checks establish software behavior, not human-equivalent clicking or detection resistance at another speed.
