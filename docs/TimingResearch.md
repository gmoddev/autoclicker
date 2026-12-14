# Click timing research and implementation

For current target-scaled Personal mode, see [Personal tempo](PersonalTempo.md). The version-1.8 raw-sampling behavior below remains available for existing profiles with target scaling disabled.

Research date: December 12, 2026.

The supplied illustration distinguishes fixed spacing, independent random spacing, and human clicking. It is illustrative, not a measurement of PulseClick, a person, or a game. Published finger-tapping research supports studying the sequence of intervals, including changes over time, rather than judging a pattern from a few marks.

## Multilingual findings

| Language and source | Relevant finding | Limit for PulseClick |
| --- | --- | --- |
| English: Madison, 2001, [Variability in isochronous tapping: higher order dependencies as a function of intertap interval](https://pubmed.ncbi.nlm.nih.gov/11318056/) | In an unpaced tapping task, interval variation included drift and serial dependencies. Their contributions varied with the interval. | The tested intervals were 0.4–2.2 seconds. This does not validate a model for rapid mouse clicks. |
| English: Liu, Forrester and Whitall, 2006, [A Note on Time–Frequency Analysis of Finger Tapping](https://pmc.ncbi.nlm.nih.gov/articles/PMC2670435/) | Tapping can change over time; time and frequency analysis can reveal behavior obscured by a single average. | The examples are small demonstrations of finger movement, not a general mouse-click dataset. |
| Japanese: [松嶋・對馬, 2014, 高齢者における示指と足部の３分間セルフペース・タッピング運動の特性](https://www.jstage.jst.go.jp/article/hirosakiigaku/65/2-4/65_209/_article/-char/ja) | The study compares finger and foot tapping in younger and older participants. Speed and interval variability need separate consideration, including changes across a trial. | Its task and participant groups do not establish a universal clicking distribution. |
| Spanish: Silva and Laje, [El contexto de perturbación en finger tapping con metrónomo calibra el mecanismo de corrección de errores](https://revistadivulgatio.web.unq.edu.ar/entradas-ejemplares/el-contexto-de-perturbacion-en-finger-tapping-con-metronomo-calibra-el-mecanismo-de-correccion-de-errores-%EF%80%AA/) | In paced tapping, previous performance and temporal context affect subsequent correction. | This is an adapted translation of the authors' English research, not an independent replication. Paced tapping differs from unconstrained clicking. |
| Portuguese: [USP catalog, Análise psicofísica de medidas subjetivas de tempo em contexto rítmico](https://teses.usp.br/teses/disponiveis/47/47135/tde-10022010-170351/pt-br.html) | The indexed abstract discusses variability in spontaneous, paced and continuation tapping. | Only the indexed catalog abstract was available during this review; the thesis was not used to choose numerical parameters. |

The relevant ecosystems include Japanese motor-control research and game-development publications, Chinese digital-signal-processing education, German stochastic-process teaching, Russian production engineering discussions, and the Rust open-source community. Native terminology included `セルフペース・タッピング`, `タッピング間隔のばらつき`, `指数移動平均`, `随机信号`, `自相关`, `一阶低通滤波器`, `AR(1)-Prozess`, `Autokorrelationsfunktion`, and `экспоненциальное сглаживание`. Searches covered papers, lecture and conference material, engineering documentation, blogs, repositories and developer discussions. Language coverage does not make the underlying experiments independent.

## Engineering cross-checks

| Original title and URL | Translated finding and evidence level | Applicability |
| --- | --- | --- |
| Chinese: Datawhale, [1.5 随机信号理论](https://github.com/datawhalechina/signal-to-intelligence/blob/main/docs/01_dsp/05_random_signals.md) | Random-signal theory. The open educational material distinguishes probability distributions, variance, autocorrelation and power spectra. Colored noise can retain neighboring-sample correlation. This is a technical reference, not a human-click experiment. | Verify temporal dependence separately from rate bounds and average CPS. A graph with uneven spacing alone is insufficient. |
| German: Josef Leydold / WU Wien, [Mathematische Methoden in den Wirtschaftswissenschaften, Aufbaukurs](https://statmath.wu.ac.at/courses/mmwi-finmath/Aufbaukurs/handouts/handout-all.pdf), ARMA lecture pages 87–88 | Mathematical methods, advanced course. The AR(1) lecture derives stability for absolute coefficient below one, stationary variance `innovation variance / (1 - coefficient²)`, and geometrically decaying autocorrelation. This supplies mathematical validation rather than a production anecdote. | Center the bounded uniform innovations, account for their scaled variance, and test the resulting variance and correlation. It does not establish human-equivalent behavior. |
| Japanese: toyolab, [多重指数移動平均(DEMA, TEMA)のPythonによる実装比較](https://qiita.com/toyolab/items/58c33f220cc3f519bfc1) | Comparison of Python implementations of multiple exponential moving averages. The article includes recursive-filter implementations, initial-state handling and local benchmarks, including 717 µs and 488 µs for two DEMA implementations in its setup. These are author-reported measurements. | Initialization and constant-state recursion are relevant. Python batch timings do not predict Rust per-click costs and are not used as PulseClick performance evidence. |
| Russian: Контур, [Как Контур балансирует нагрузку в микросервисах](https://habr.com/ru/companies/skbkontur/articles/539410/) | How Kontur balances microservice load. The production account uses exponential smoothing to reduce abrupt changes and explains the resulting response-time tradeoff. Its sub-minute time constant concerns load balancing, not motor timing. | Supports assessing smoothness versus responsiveness. No numerical time constant is transferred to the clicker. This is an engineering report, not independent behavioral validation. |
| Russian: PTC Mathcad, [Сглаживание данных](https://support.ptc.com/help/mathcad/r12.0/ru/PTC_Mathcad_Help/data_smoothing.html) | Data smoothing. Vendor documentation distinguishes exponential smoothing as an IIR filter from windowed moving averages as FIR filters. | Confirms the implementation category and why a single prior state is sufficient. Documentation in another language is not a separate behavioral experiment. |
| Rust: [EmaFilter](https://docs.rs/rustyfarian-esp-hal-peripherals/0.3.0/rustyfarian_esp_hal_peripherals/struct.EmaFilter.html) and [Ewma](https://docs.rs/algo-accum/0.2.1/algo_accum/struct.Ewma.html) | Open-source API documentation shows first-sample initialization and small-state recursive updates. Their input-weight convention uses `alpha`; PulseClick's stored memory is `1 - alpha`. | Keep the implementation local and dependency-free. PulseClick validates user-entered values and returns inline errors rather than adopting a panic-on-invalid-input constructor. |
| Japanese conference coverage: [［CEDEC 2014］ナムコ作品で見る乱数の歴史。「ゲーム世界を動かすサイコロの正体 〜 往年のナムコタイトルから学ぶ乱数の進化と応用」レポート](https://www.4gamer.net/games/042/G004287/20140905040/) | Report on the CEDEC talk about random-number generation and game applications. This is conference reporting, not a controlled clicking study. | Reviewed as implementation context. It does not justify a human-timing coefficient or a change to the repository's existing random generator. |
| Rust developer discussion: [My first crate: simple_moving_average](https://www.reddit.com/r/rust/comments/prw5k8) | Discussion of a smoothing library motivated by game-engine signals. It is developer experience, not an independently replicated performance result. | Considered alternatives, but a windowed/general-purpose smoothing dependency is unnecessary for this two-field state machine. |

The mathematical cross-check is independent of the behavioral papers. With centered samples, the innovation variance is `(1 - Memory)² / 12`. The AR(1) variance relation therefore yields `(1 - Memory) / (1 + Memory) / 12`, and settled lag-k correlation is `Memory^k`. At 80% smoothness, 50,000 deterministic samples with seed 71 produced mean `0.5000`, variance `0.009183` versus theoretical `0.009259`, and lag-one correlation `0.7959`. These are PulseClick sampler-test measurements, not measurements of a person. The first sample starts directly from a uniform draw, so the stationary relation describes the settled process rather than its initial transient.

Against this repository's contracts, a bounded recursive sampler fits the existing per-click scheduling path, needs no allocation or new dependency, resets with each worker job, and leaves cancellation, double-click counting, recorded playback, and ramp composition intact. Smoothness is per click rather than per second, so its wall-clock timescale changes with CPS. Sources describing moving-average, AR(1), IIR and EMA processes cross-check the mathematics; none is evidence that a first-order filter reproduces all human clicking.

These sources justify offering temporal dependence as a separate synthetic option. They do not establish that all human clicking has positive correlation, follows a particular distribution, or can be reproduced with one filter. No personal clicking dataset was collected or fitted.

## Implemented configuration

Under **Show advanced**, enable **Random CPS** and use the controls below Profiles:

| Configuration variable | UI | Values and default |
| --- | --- | --- |
| `TimingPattern` | Timing pattern | `Independent = 0` (default), `Correlated = 1`, `Bell = 2`, `Drift = 3`, `Motor = 4`, `Personal = 5` |
| `TimingMemory` | Timing smoothness (%) | Internal fraction `0.0–0.95`; UI `0–95`; default `0.8` / 80% |

Independent mode retains the existing fresh uniform CPS sample for each click. Correlated mode uses a bounded exponential filter:

```text
Innovation = uniform sample in [0, 1)
First sample = Innovation
Next sample = Memory * PreviousSample + (1 - Memory) * Innovation
TargetCps = MinCps + (MaxCps - MinCps) * Sample
```

At 80% smoothness, each sample retains 80% of the preceding sample and takes 20% from a fresh draw. Zero smoothness reproduces the independent sequence for the same seed. Increasing smoothness also reduces the stationary spread around the midpoint; it does not preserve a uniform marginal distribution. The stationary unit-sample variance is `(1 - Memory) / (1 + Memory) / 12`. Min and Max remain bounds, not a promise to visit both endpoints in a session.

The filter and the 80% default are engineering choices, not parameters estimated by the cited studies. This is a first-order bounded process, not a validated human motor model or a claim to reproduce long-range pink noise. No detection or human-equivalence validation was performed.

## Behavior and compatibility

- Pattern selection takes effect only when Random CPS is enabled. Optional hold duration and session slowdown also apply to fixed intervals.
- The target stays within Min/Max CPS. If Ramp up is enabled, its configured start CPS and duration still control the approach to that target.
- CPS continues to count individual clicks in double-click mode.
- Recorded playback keeps its recorded delays; it is not resampled.
- Every new clicking session gets fresh pattern state. Held release, F12, duration, focus-loss, lock and sleep cancellation keep the same behavior.
- Sampling uses constant work and constant additional state per click, with no per-click allocation or polling loop. Personal recordings occupy bounded profile storage. Nonzero holds split down/up input and use the existing cancellable condition-variable wait.
- Profiles now save format 4, with the rhythm configuration in a hexadecimal JSON line per profile. Formats 1–3 remain readable. Formats 1 and 2 load with independent timing and 80% stored smoothness; format 3 retains its pattern. Before conversion, the original file is copied to the matching `profiles-v1-backup.txt`, `profiles-v2-backup.txt`, or `profiles-v3-backup.txt` without replacing an existing backup. Older app versions cannot read format 4.

## Version 1.8: additional patterns and local measurement

Further searches used Japanese `タッピング Wing モデル`, Chinese `敲击 计时 运动延迟`, and German `Block-Bootstrap Zeitreihen` alongside the existing signal-processing references. Relevant additional sources:

| Original title and source | Finding and applicability |
| --- | --- |
| Wing and Kristofferson, [Response delays and the timing of discrete motor responses](https://link.springer.com/content/pdf/10.3758/BF03198607.pdf) | The original two-process account expresses an interval as a clock interval plus the difference between consecutive motor delays. Independent motor delays can yield negative lag-one covariance. This supports offering a different dependence structure, rather than assuming every human sequence has positive correlation. It does not calibrate rapid mouse clicking. |
| Japanese doctoral thesis, [周期的なリズム拍タッピングが裏拍動作のタイミング生成に与える影響](https://tohoku.repo.nii.ac.jp/record/69852/files/140924-Uchino-3305-1.pdf), figure 40 | The thesis discusses the Wing-Kristofferson model for on-beat tapping and compares other phase and coordination models. This is Japanese research context, not independent validation of PulseClick or its defaults. |
| German Deutsche Aktuarvereinigung, [Regulierung und Validierung von KI-Modellen](https://aktuar.de/content/PDF/Fachwissen/2024-02-26_DAV-Ergebnisbericht_Regulierung_und_Validierung_von_KI-Modellen.pdf), section 8.2.4, p. 59 | The technical report distinguishes independent resampling from block resampling for time series with dependence and references R's `tsboot`. This cross-checks using consecutive observations together. Its application is actuarial validation, not motor behavior. |

The additional implementations are deliberately explicit:

- **Bell:** `BaseInterval * (1 + JitterPercent/100 * Z)`. `Z` is the sum of twelve independent uniform draws minus six, a bounded unit-variance bell approximation, not an exact Gaussian.
- **Drift:** `A = exp(-ElapsedDeltaMs / DriftTimescaleMs)` and `Drift = A*Drift + sqrt(1-A*A)*Z`. Independent jitter and drift have separate amplitudes. The time constant uses actual elapsed time between samples; the process begins at zero rather than stationary initialization.
- **Motor:** adds `MotorNow - MotorPrevious` to the drift/jitter interval, with independent bell samples scaled by `MotorVariationMs`. With drift and jitter disabled and no clipping, this component has lag-one correlation -0.5. Combining it with drift, bounds, ramp and slowdown changes that result. This is inspired by the two-process equation, without fitting or claiming its behavioral assumptions hold for a player.
- **Personal:** samples circular blocks of up to eight consecutive training interval/hold pairs, with random starting indices. Circular wrapping gives every stored sample equal inclusion probability. Block joins and wrapping introduce artificial transitions. Eight is an engineering choice, not a statistically estimated block length. No validation sample enters the generator, and no mean-rate normalization is applied.
- **Slowdown:** divides the interval by `1 - SlowdownPercent/100 * min(Elapsed/SlowdownSeconds, 1)`. It is a configurable speed curve, not inferred physiological fatigue. Bounds can limit the resulting slowdown.
- **Hold:** uses a uniform configured range, or the paired training hold in Personal mode. The result is limited to 200 ms and 80% of the interval. Zero uses the existing batched down/up path. Nonzero holds attempt up on completion, cancellation, delivery failure and unwind; a failed up is attempted once more. Windows may still reject injected input.

| Profile `Rhythm` variable | Range | Default |
| --- | --- | --- |
| `JitterPercent` | 0–50 | 5 |
| `DriftPercent` | 0–50 | 3 |
| `DriftTimescaleMs` | 50–60000 | 3000 |
| `MotorVariationMs` | 0–100 | 2 |
| `HoldMinMs`, `HoldMaxMs` | 0–200, ordered | 0, 0 |
| `SlowdownPercent` | 0–80 | 0, disabled |
| `SlowdownSeconds` | 1–86400 | 120 |
| `Training`, `Validation` | Separate arrays of `[IntervalMs, HoldMs]`, at most 10000 pairs each | Empty |

Only the relevant fields affect each mode. Bell uses jitter; Drift uses jitter, drift and timescale; Motor adds motor variation; Personal uses training pairs. Configured holds and slowdown are optional overlays. In Personal mode, recorded holds take precedence over the hold range. Independent and Correlated keep their existing sampling algorithms. All modes respect the absolute 1 ms minimum interval. CPS bounds apply after ramp-up; recording playback is unchanged.

The tester records only explicitly started, window-local left-click runs. A run lasts up to 30 seconds and finishes on F12, focus loss, session lock or sleep. Completed down-to-down intervals and the second click's down-to-up duration are timestamped with `Instant`, a monotonic clock. These are application-message observations, not hardware timestamps. Message-queue delays, mouse characteristics and system load remain measurement limitations. Initial and incomplete clicks do not count as intervals.

The comparison generates 1000 personal intervals with a fixed seed and compares their empirical CDF with the held-out validation run using a two-sample KS distance. It does not compute a p-value because serial dependence violates the usual independent-sample assumptions. It checks the interval distribution only, not hold distributions, full serial structure, reaction to stimuli, fatigue, detection, or human equivalence. At least 20 intervals per run is a usability minimum, not evidence of statistical adequacy. Runs can differ naturally across tasks and days. No personal human dataset or in-game validation was collected during development.

## Verification

Deterministic tests compare independent and correlated sequences over 50,000 samples, check their lag-one correlation and bounds, verify zero-memory equivalence and new-session reset, and test rate bounds and ramp composition. Profile and native UI tests cover migration, persistence, smoothness validation and view changes. These checks validate the implementation, not similarity to human clicking or behavior inside a game.
