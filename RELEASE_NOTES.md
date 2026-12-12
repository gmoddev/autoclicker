PulseClick 1.7 adds a configurable timing pattern for random CPS.

- Enable Random CPS and choose Independent randomness or Correlated variation in the Advanced sidebar.
- Set Timing smoothness from 0–95%. Correlated variation blends successive samples while respecting the target CPS bounds. Higher values produce more gradual changes and a narrower spread around the midpoint.
- Pattern settings are saved per profile and remain active when Advanced is hidden. Existing profiles retain independent randomness.
- Every activation starts a fresh pattern. Ramp, held activation, duration and focus protection keep their existing behavior. Recording playback keeps its recorded timing.
- The new controls fit in the existing window without reducing button sizes.
- Added multilingual research notes across Japanese, Chinese, German, Russian, English and Spanish material, plus a Portuguese catalog reference. Mathematical results, engineering accounts and behavioral evidence are distinguished. The filter is an engineering choice rather than a validated human clicking model.
- Profile format 3 reads older formats and keeps a backup before converting them.

Validated with 49 offline tests, including bounded sampling, sequence correlation, zero-smoothness equivalence, session reset, CPS bounds, ramp composition, profile migration and native UI persistence. No in-game or human-equivalence validation was performed.

Read the [research and configuration notes](https://github.com/gmoddev/autoclicker/blob/main/docs/TimingResearch.md).

Download **PulseClickSetup.exe** to install or update, or use the portable ZIP. Close older copies before installing. Startup never starts clicking automatically.
