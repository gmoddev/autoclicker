//! Prepared personal-tempo model. Raw recordings remain unchanged.
#![allow(non_upper_case_globals)]
use crate::{rhythm::Options, Profile, RandomUnit};
use std::time::Duration;

pub const PauseMs: f64 = 500.0;
const ReleaseMs: f64 = 1.0;
#[derive(Clone, Debug)]
pub struct Cycle {
    pub Ratio: f64,
    pub Duty: f64,
}
pub struct Model {
    pub Cycles: Vec<Cycle>,
    pub ExcludedPauses: usize,
    pub Clipped: usize,
    pub HoldsAdjusted: usize,
    pub MeanMs: f64,
    pub CvPercent: f64,
}
impl Model {
    pub fn New(P: &Profile) -> Result<Self, String> {
        let O = &P.Rhythm;
        O.Validate()?;
        let Target = 1000.0 / O.PersonalTargetCps;
        let (Lower, Upper) = if O.PersonalBounds {
            if !P.MinCps.is_finite()
                || !P.MaxCps.is_finite()
                || P.MinCps <= 0.0
                || P.MaxCps < P.MinCps
                || !(P.MinCps..=P.MaxCps).contains(&O.PersonalTargetCps)
            {
                return Err("Personal target CPS must fit within the main Min/Max limits, or turn those limits off in Personal tempo.".into());
            }
            (
                (1000.0 / P.MaxCps).max(1.0),
                (1000.0 / P.MinCps).min(86400000.0),
            )
        } else {
            (1.0, 86400000.0)
        };
        if Lower > Upper || Target < Lower || Target > Upper {
            return Err("The personal target cannot fit within the interval limits.".into());
        }
        // Hold[i] follows click i; Interval[i+1] ends at the next click.
        // The unpaired first interval and last hold have no complete cycle.
        let mut ExcludedPauses = 0;
        let Raw: Vec<_> = O
            .Training
            .windows(2)
            .filter_map(|W| {
                let Interval = W[1].IntervalMs;
                if !O.PersonalIncludePauses && Interval >= PauseMs {
                    ExcludedPauses += 1;
                    None
                } else {
                    Some((Interval, W[0].HoldMs))
                }
            })
            .collect();
        if Raw.len() < 2 {
            return Err("Not enough complete click cycles remain. Record another training run or include recorded pauses.".into());
        }
        let Average = Raw.iter().map(|C| C.0).sum::<f64>() / Raw.len() as f64;
        let Residuals: Vec<_> = Raw
            .iter()
            .map(|C| (C.0 / Average).powf(O.PersonalStrength / 100.0))
            .collect();
        let MeanResidual = Residuals.iter().sum::<f64>() / Residuals.len() as f64;
        let Normalized: Vec<_> = Residuals.iter().map(|R| R / MeanResidual).collect();
        // Calibrate the mean after optional clipping, rather than biasing the target.
        let (mut Low, mut High) = (
            0.0,
            Target / Normalized.iter().copied().fold(f64::INFINITY, f64::min),
        );
        for _ in 0..48 {
            let Middle = (Low + High) / 2.0;
            let Mean = Normalized
                .iter()
                .map(|R| (R * Middle).clamp(Lower, Upper))
                .sum::<f64>()
                / Raw.len() as f64;
            if Mean < Target {
                Low = Middle;
            } else {
                High = Middle;
            }
        }
        let Scale = (Low + High) / 2.0;
        let mut Clipped = 0;
        let mut HoldsAdjusted = 0;
        let Cycles: Vec<_> = Raw
            .iter()
            .zip(&Normalized)
            .map(|(&(Interval, Hold), Ratio)| {
                let Before = Ratio * Scale;
                let Ms = Before.clamp(Lower, Upper);
                if Before < Lower - 1e-8 || Before > Upper + 1e-8 {
                    Clipped += 1;
                }
                let Duty = (Hold / Interval).clamp(0.0, 1.0);
                if Hold > Interval || (Ms * Duty - LimitHold(Ms, Duty)).abs() > 1e-8 {
                    HoldsAdjusted += 1;
                }
                Cycle {
                    Ratio: Ms / Target,
                    Duty,
                }
            })
            .collect();
        let MeanMs = Cycles.iter().map(|C| C.Ratio * Target).sum::<f64>() / Cycles.len() as f64;
        let CvPercent = (Cycles
            .iter()
            .map(|C| (C.Ratio * Target - MeanMs).powi(2))
            .sum::<f64>()
            / Cycles.len() as f64)
            .sqrt()
            / MeanMs
            * 100.0;
        Ok(Self {
            Cycles,
            ExcludedPauses,
            Clipped,
            HoldsAdjusted,
            MeanMs,
            CvPercent,
        })
    }
    fn Period(&self, Index: usize, P: &Profile, Elapsed: f64) -> f64 {
        let O = &P.Rhythm;
        let Slowdown =
            1.0 - O.SlowdownPercent / 100.0 * (Elapsed / O.SlowdownSeconds).clamp(0.0, 1.0);
        let mut Ms =
            self.Cycles[Index].Ratio * P.Delay(Elapsed, 0.5).as_secs_f64() * 1000.0 / Slowdown;
        if O.PersonalBounds && !(P.Ramp && Elapsed < P.RampSeconds) {
            Ms = Ms.clamp(1000.0 / P.MaxCps, 1000.0 / P.MinCps);
        }
        Ms.clamp(1.0, 86400000.0)
    }
}
fn LimitHold(NextMs: f64, Duty: f64) -> f64 {
    (NextMs * Duty)
        .min(200.0)
        .min((NextMs - ReleaseMs).max(0.0))
}
pub struct Sampler {
    pub Model: Model,
    Index: usize,
    BlockLeft: usize,
    PendingMs: Option<f64>,
}
impl Sampler {
    pub fn New(P: &Profile) -> Result<Self, String> {
        Ok(Self {
            Model: Model::New(P)?,
            Index: 0,
            BlockLeft: 0,
            PendingMs: None,
        })
    }
    fn NextIndex(&mut self, Seed: &mut u64) -> usize {
        if self.BlockLeft == 0 {
            self.Index = (RandomUnit(Seed) * self.Model.Cycles.len() as f64) as usize;
            self.BlockLeft = self.Model.Cycles.len().min(8);
        }
        let Index = self.Index;
        self.Index = (self.Index + 1) % self.Model.Cycles.len();
        self.BlockLeft -= 1;
        Index
    }
    pub fn Next(&mut self, P: &Profile, Elapsed: f64, Seed: &mut u64) -> (Duration, Duration) {
        let Incoming = if let Some(Ms) = self.PendingMs.take() {
            Ms
        } else {
            let I = self.NextIndex(Seed);
            self.Model.Period(I, P, Elapsed)
        };
        let Next = self.NextIndex(Seed);
        // Look ahead one interval. This hold belongs to the click after Incoming,
        // and must fit the following interval, including across block joins/ramp.
        let Outgoing = self.Model.Period(Next, P, Elapsed + Incoming / 1000.0);
        self.PendingMs = Some(Outgoing);
        let Hold = LimitHold(Outgoing, self.Model.Cycles[Next].Duty);
        (
            Duration::from_secs_f64(Incoming / 1000.0),
            Duration::from_secs_f64(Hold / 1000.0),
        )
    }
}
pub fn Preview(O: &Options, Min: f64, Max: f64) -> String {
    if !O.PersonalScale {
        return "Recorded tempo. Enable target scaling to change the average CPS.\r\nExisting Min/Max limits still apply; raw recordings are kept.".into();
    }
    let P = Profile {
        Random: true,
        Rhythm: O.clone(),
        MinCps: Min,
        MaxCps: Max,
        ..Profile::default()
    };
    match Model::New(&P) {
        Ok(M) => format!("Target {:.2} CPS | variation {:.1}% | {} complete cycles\r\n{} pauses excluded | {} intervals limited | {} holds adjusted",1000.0/M.MeanMs,M.CvPercent,M.Cycles.len(),M.ExcludedPauses,M.Clipped,M.HoldsAdjusted),
        Err(E) => E,
    }
}
#[cfg(test)]
mod Tests {
    use super::*;
    use crate::{rhythm::Sample, TimingPattern};
    fn ProfileData() -> Profile {
        let mut P = Profile {
            Random: true,
            TimingPattern: TimingPattern::Personal,
            ..Profile::default()
        };
        P.Rhythm.Training = (0..50)
            .map(|I| Sample {
                IntervalMs: [70.0, 100.0, 140.0, 90.0, 120.0][I % 5],
                HoldMs: 25.0,
            })
            .collect();
        P.Rhythm.Validation = P.Rhythm.Training.clone();
        P
    }
    #[test]
    fn ScalingPreservesNormalizedVariationAndRawData() {
        let P = ProfileData();
        let Before = P.Rhythm.clone();
        let M = Model::New(&P).unwrap();
        assert!((M.MeanMs - 50.0).abs() < 1e-9);
        let First = M.Cycles[0].Ratio / P.Rhythm.Training[1].IntervalMs;
        for (C, W) in M.Cycles.iter().zip(P.Rhythm.Training.windows(2)) {
            assert!((C.Ratio / W[1].IntervalMs - First).abs() < 1e-9);
            assert!((C.Duty - W[0].HoldMs / W[1].IntervalMs).abs() < 1e-9);
        }
        assert_eq!(Before, P.Rhythm);
        assert_eq!(M.Clipped, 0);
    }
    #[test]
    fn ZeroStrengthIsFlatAndHalfStrengthReducesSpread() {
        let mut P = ProfileData();
        let Full = Model::New(&P).unwrap().CvPercent;
        P.Rhythm.PersonalStrength = 50.0;
        assert!(Model::New(&P).unwrap().CvPercent < Full);
        P.Rhythm.PersonalStrength = 0.0;
        assert!(Model::New(&P)
            .unwrap()
            .Cycles
            .iter()
            .all(|C| (C.Ratio - 1.0).abs() < 1e-9));
    }
    #[test]
    fn PausesAreExplicitAndNeverRemovedFromTheRecording() {
        let mut P = ProfileData();
        P.Rhythm.Training[20].IntervalMs = 1332.6;
        let Without = Model::New(&P).unwrap();
        assert_eq!(Without.ExcludedPauses, 1);
        P.Rhythm.PersonalIncludePauses = true;
        let With = Model::New(&P).unwrap();
        assert_eq!(With.ExcludedPauses, 0);
        assert_eq!(With.Cycles.len(), Without.Cycles.len() + 1);
        assert!((With.MeanMs - 50.0).abs() < 1e-8);
        assert_eq!(P.Rhythm.Training[20].IntervalMs, 1332.6);
        for S in &mut P.Rhythm.Training {
            S.IntervalMs = 1000.0;
        }
        P.Rhythm.PersonalIncludePauses = false;
        assert!(Model::New(&P).is_err());
    }
    #[test]
    fn OptionalBoundsCalibrateTheMeanInsteadOfFlatteningAtOneEdge() {
        let mut P = ProfileData();
        P.MinCps = 18.0;
        P.MaxCps = 22.0;
        P.Rhythm.PersonalBounds = true;
        let M = Model::New(&P).unwrap();
        assert!(M.Clipped > 0);
        assert!((1000.0 / M.MeanMs - 20.0).abs() < 1e-8);
        assert!(M
            .Cycles
            .iter()
            .all(|C| (1000.0 / 22.0 - 1e-8..=1000.0 / 18.0 + 1e-8).contains(&(C.Ratio * 50.0))));
        P.MinCps = 21.0;
        assert!(Model::New(&P).is_err());
        P.MinCps = 20.0;
        P.MaxCps = 20.0;
        assert!(Model::New(&P)
            .unwrap()
            .Cycles
            .iter()
            .all(|C| (C.Ratio - 1.0).abs() < 1e-9));
    }
    #[test]
    fn LookaheadAlignsHoldsToTheFollowingIntervalAcrossBlockJoinsAndRamp() {
        let mut P = ProfileData();
        P.Rhythm.Training = (0..40)
            .map(|I| Sample {
                IntervalMs: if I % 2 == 0 { 50.0 } else { 200.0 },
                HoldMs: if I % 2 == 0 { 150.0 } else { 40.0 },
            })
            .collect();
        P.Ramp = true;
        P.StartCps = 5.0;
        P.RampSeconds = 2.0;
        let mut S = Sampler::New(&P).unwrap();
        let mut Seed = 42;
        let mut Elapsed = 0.0;
        let mut Hold = Duration::ZERO;
        let mut LongerThanIncoming = false;
        for _ in 0..2000 {
            let (D, H) = S.Next(&P, Elapsed, &mut Seed);
            assert!(Hold + Duration::from_micros(999) <= D);
            LongerThanIncoming |= H > D;
            assert!(H <= Duration::from_millis(200));
            Elapsed += D.as_secs_f64();
            Hold = H;
        }
        assert!(LongerThanIncoming);
    }
    #[test]
    fn RampAndSlowdownAdjustPersonalTempo() {
        let mut P = ProfileData();
        P.Rhythm.PersonalStrength = 0.0;
        P.Ramp = true;
        P.StartCps = 5.0;
        P.RampSeconds = 1.0;
        let M = Model::New(&P).unwrap();
        assert!((M.Period(0, &P, 0.0) - 200.0).abs() < 1e-8);
        assert!((M.Period(0, &P, 1.0) - 50.0).abs() < 1e-8);
        P.Rhythm.SlowdownPercent = 50.0;
        P.Rhythm.SlowdownSeconds = 10.0;
        assert!((M.Period(0, &P, 10.0) - 100.0).abs() < 1e-8);
    }
    #[test]
    fn HeldOutDataCannotChangeGenerationAndSessionsStartFresh() {
        let P = ProfileData();
        let mut Q = P.clone();
        Q.Rhythm.Validation.clear();
        let (mut A, mut B) = (Sampler::New(&P).unwrap(), Sampler::New(&Q).unwrap());
        let (mut X, mut Y) = (7, 7);
        let mut Sum = 0.0;
        for _ in 0..50000 {
            let Pair = A.Next(&P, 0.0, &mut X);
            assert_eq!(Pair, B.Next(&Q, 0.0, &mut Y));
            Sum += Pair.0.as_secs_f64();
        }
        assert!((50000.0 / Sum - 20.0).abs() < 0.1);
        let mut Fresh = Sampler::New(&P).unwrap();
        let mut Again = Sampler::New(&P).unwrap();
        let (mut X, mut Y) = (7, 7);
        assert_eq!(Fresh.Next(&P, 0.0, &mut X), Again.Next(&P, 0.0, &mut Y));
    }
    #[test]
    fn LegacyOptionsRetainRecordedTempoAndRejectMalformedNewFields() {
        let mut J: serde_json::Value = serde_json::from_str(&Options::default().Encode()).unwrap();
        for Key in [
            "PersonalScale",
            "PersonalTargetCps",
            "PersonalStrength",
            "PersonalIncludePauses",
            "PersonalBounds",
        ] {
            J.as_object_mut().unwrap().remove(Key);
        }
        let O = Options::Decode(&J.to_string()).unwrap();
        assert!(!O.PersonalScale && !O.PersonalIncludePauses && !O.PersonalBounds);
        assert!(Options::DecodeVersion(&J.to_string(), true).is_err());
        let mut P = ProfileData();
        P.Rhythm = O;
        P.Rhythm.Training = vec![
            Sample {
                IntervalMs: 100.0,
                HoldMs: 20.0
            };
            25
        ];
        let mut S = crate::rhythm::State::New(&P).unwrap();
        let mut Seed = 7;
        assert_eq!(
            S.Delay(&P, Duration::from_millis(50), 0.0, &mut Seed).0,
            Duration::from_millis(100)
        );
        J["PersonalScale"] = serde_json::json!("yes");
        assert!(Options::Decode(&J.to_string()).is_err());
        J["PersonalScale"] = serde_json::json!(true);
        J["PersonalTargetCps"] = serde_json::json!(0);
        assert!(Options::Decode(&J.to_string()).is_err());
    }
    #[test]
    #[ignore = "Requires the user's local recording; never commit that recording"]
    fn LocalRecordingAtTwentyCps() {
        let Path = std::env::var("PULSECLICK_RHYTHM_DATA")
            .expect("Set PULSECLICK_RHYTHM_DATA to a snapshot of profiles.txt");
        let Before = std::fs::read(&Path).unwrap();
        let (Profiles, Selected) = crate::Decode(std::str::from_utf8(&Before).unwrap()).unwrap();
        let mut P = Profiles[Selected].clone();
        P.Rhythm.PersonalScale = true;
        P.Rhythm.PersonalTargetCps = 20.0;
        P.Rhythm.PersonalBounds = false;
        P.Rhythm.PersonalIncludePauses = false;
        let M = Model::New(&P).unwrap();
        assert!((1000.0 / M.MeanMs - 20.0).abs() < 1e-8);
        let Start = std::time::Instant::now();
        let mut S = Sampler::New(&P).unwrap();
        let mut Seed = 55;
        let mut Sum = 0.0;
        let mut PreviousHold = Duration::ZERO;
        for _ in 0..100000 {
            let (D, H) = S.Next(&P, Sum, &mut Seed);
            assert!(PreviousHold + Duration::from_micros(999) <= D);
            Sum += D.as_secs_f64();
            PreviousHold = H;
        }
        eprintln!("[PulseClick:PersonalTempo] {} recorded intervals, {} model cycles, {} pauses excluded, {:.2}% CV; simulated rate {:.4} CPS; 100000 intervals in {:?}",P.Rhythm.Training.len(),M.Cycles.len(),M.ExcludedPauses,M.CvPercent,100000.0/Sum,Start.elapsed());
        assert!((100000.0 / Sum - 20.0).abs() < 0.2);
        assert_eq!(std::fs::read(&Path).unwrap(), Before);
    }
}
