use crate::{Profile, RandomUnit, TimingPattern};
use std::time::Duration;
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub IntervalMs: f64,
    pub HoldMs: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub JitterPercent: f64,
    pub DriftPercent: f64,
    pub DriftTimescaleMs: f64,
    pub MotorVariationMs: f64,
    pub HoldMinMs: f64,
    pub HoldMaxMs: f64,
    pub SlowdownPercent: f64,
    pub SlowdownSeconds: f64,
    pub Training: Vec<Sample>,
    pub Validation: Vec<Sample>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            JitterPercent: 5.0,
            DriftPercent: 3.0,
            DriftTimescaleMs: 3000.0,
            MotorVariationMs: 2.0,
            HoldMinMs: 0.0,
            HoldMaxMs: 0.0,
            SlowdownPercent: 0.0,
            SlowdownSeconds: 120.0,
            Training: vec![],
            Validation: vec![],
        }
    }
}
impl Options {
    pub fn Validate(&self) -> Result<(), String> {
        for (Value, Min, Max) in [
            (self.JitterPercent, 0.0, 50.0),
            (self.DriftPercent, 0.0, 50.0),
            (self.DriftTimescaleMs, 50.0, 60000.0),
            (self.MotorVariationMs, 0.0, 100.0),
            (self.HoldMinMs, 0.0, 200.0),
            (self.HoldMaxMs, 0.0, 200.0),
            (self.SlowdownPercent, 0.0, 80.0),
            (self.SlowdownSeconds, 1.0, 86400.0),
        ] {
            if !Value.is_finite() || Value < Min || Value > Max {
                return Err("A rhythm setting is outside its allowed range.".into());
            }
        }
        if self.HoldMinMs > self.HoldMaxMs {
            return Err("Minimum hold duration cannot exceed maximum.".into());
        }
        for Samples in [&self.Training, &self.Validation] {
            if Samples.len() > 10000
                || Samples.iter().any(|S| {
                    !S.IntervalMs.is_finite()
                        || !S.HoldMs.is_finite()
                        || S.IntervalMs < 1.0
                        || S.IntervalMs > 100000.0
                        || S.HoldMs < 0.0
                        || S.HoldMs > 10000.0
                })
            {
                return Err("Invalid personal timing samples.".into());
            }
        }
        Ok(())
    }
    pub fn Encode(&self) -> String {
        serde_json::json!({"JitterPercent":self.JitterPercent,"DriftPercent":self.DriftPercent,"DriftTimescaleMs":self.DriftTimescaleMs,"MotorVariationMs":self.MotorVariationMs,"HoldMinMs":self.HoldMinMs,"HoldMaxMs":self.HoldMaxMs,"SlowdownPercent":self.SlowdownPercent,"SlowdownSeconds":self.SlowdownSeconds,"Training":self.Training.iter().map(|S|[S.IntervalMs,S.HoldMs]).collect::<Vec<_>>(),"Validation":self.Validation.iter().map(|S|[S.IntervalMs,S.HoldMs]).collect::<Vec<_>>()}).to_string()
    }
    pub fn Decode(Text: &str) -> Result<Self, String> {
        if Text.len() > 1000000 {
            return Err("Personal profile is too large.".into());
        }
        let V: serde_json::Value =
            serde_json::from_str(Text).map_err(|_| "Invalid rhythm settings")?;
        let N = |K: &str| {
            V[K].as_f64()
                .ok_or_else(|| format!("Missing rhythm setting {K}"))
        };
        let Read = |K: &str| -> Result<Vec<Sample>, String> {
            V[K].as_array()
                .ok_or("Missing timing samples")?
                .iter()
                .map(|A| {
                    Ok(Sample {
                        IntervalMs: A[0].as_f64().ok_or("Invalid interval")?,
                        HoldMs: A[1].as_f64().ok_or("Invalid hold")?,
                    })
                })
                .collect()
        };
        let R = Self {
            JitterPercent: N("JitterPercent")?,
            DriftPercent: N("DriftPercent")?,
            DriftTimescaleMs: N("DriftTimescaleMs")?,
            MotorVariationMs: N("MotorVariationMs")?,
            HoldMinMs: N("HoldMinMs")?,
            HoldMaxMs: N("HoldMaxMs")?,
            SlowdownPercent: N("SlowdownPercent")?,
            SlowdownSeconds: N("SlowdownSeconds")?,
            Training: Read("Training")?,
            Validation: Read("Validation")?,
        };
        R.Validate()?;
        Ok(R)
    }
}
pub fn Mean(S: &[Sample]) -> f64 {
    S.iter().map(|X| X.IntervalMs).sum::<f64>() / S.len().max(1) as f64
}
pub fn Summary(S: &[Sample]) -> String {
    if S.is_empty() {
        return "No completed intervals yet.".into();
    }
    let M = Mean(S);
    let Sd = (S.iter().map(|X| (X.IntervalMs - M).powi(2)).sum::<f64>() / S.len() as f64).sqrt();
    let Var = S.iter().map(|X| (X.IntervalMs - M).powi(2)).sum::<f64>();
    let Lag = if Var > 0.0 {
        S.windows(2)
            .map(|W| (W[0].IntervalMs - M) * (W[1].IntervalMs - M))
            .sum::<f64>()
            / Var
    } else {
        0.0
    };
    let mut Q = S.iter().map(|X| X.IntervalMs).collect::<Vec<_>>();
    Q.sort_by(f64::total_cmp);
    format!("{} intervals | {:.2} CPS | mean {:.1} ms | CV {:.1}%\r\nP50 {:.1} ms | P95 {:.1} ms | lag-1 {:.2} | mean hold {:.1} ms",S.len(),1000.0/M,M,100.0*Sd/M,Q[Q.len()/2],Q[(Q.len()-1)*95/100],Lag,S.iter().map(|X|X.HoldMs).sum::<f64>()/S.len() as f64)
}
pub fn Normal(Seed: &mut u64) -> f64 {
    (0..12).map(|_| RandomUnit(Seed)).sum::<f64>() - 6.0
}
pub fn Comparison(O: &Options) -> String {
    if O.Training.len() < 20 || O.Validation.len() < 20 {
        return "Record at least 20 intervals in each separate run before comparing.".into();
    }
    let MeanTrain = Mean(&O.Training);
    let MeanValid = Mean(&O.Validation);
    let P = Profile {
        Random: true,
        TimingPattern: TimingPattern::Personal,
        MinCps: 0.01,
        MaxCps: 1000.0,
        Rhythm: O.clone(),
        ..Profile::default()
    };
    let mut State = State::default();
    let mut Seed = 73;
    let mut Generated = (0..1000)
        .map(|_| {
            State
                .Delay(
                    &P,
                    Duration::from_secs_f64(MeanTrain / 1000.0),
                    0.0,
                    &mut Seed,
                )
                .0
                .as_secs_f64()
                * 1000.0
        })
        .collect::<Vec<_>>();
    Generated.sort_by(f64::total_cmp);
    let mut Observed = O
        .Validation
        .iter()
        .map(|S| S.IntervalMs)
        .collect::<Vec<_>>();
    Observed.sort_by(f64::total_cmp);
    let mut Ks = 0.0f64;
    for X in Generated.iter().chain(Observed.iter()) {
        let A = Generated.partition_point(|Y| Y <= X) as f64 / Generated.len() as f64;
        let B = Observed.partition_point(|Y| Y <= X) as f64 / Observed.len() as f64;
        Ks = Ks.max((A - B).abs());
    }
    format!("Held-out comparison: training {:.2} CPS; validation {:.2} CPS\r\nGenerated vs validation interval KS distance {:.3} (smaller is closer).\r\nDistribution check only; this does not establish human equivalence.",1000.0/MeanTrain,1000.0/MeanValid,Ks)
}
#[derive(Default)]
pub struct State {
    LastElapsed: Option<f64>,
    Drift: f64,
    Motor: f64,
    Personal: usize,
    BlockLeft: usize,
}
impl State {
    pub fn Delay(
        &mut self,
        P: &Profile,
        Base: Duration,
        Elapsed: f64,
        Seed: &mut u64,
    ) -> (Duration, Duration) {
        let O = &P.Rhythm;
        let B = Base.as_secs_f64() * 1000.0;
        let Delta = self
            .LastElapsed
            .map(|Last| (Elapsed - Last) * 1000.0)
            .filter(|D| *D > 0.0)
            .unwrap_or(B);
        self.LastElapsed = Some(Elapsed);
        let mut Ms = B;
        let mut Hold = O.HoldMinMs + (O.HoldMaxMs - O.HoldMinMs) * RandomUnit(Seed);
        match if P.Random {
            P.TimingPattern
        } else {
            TimingPattern::Independent
        } {
            TimingPattern::Bell => Ms = B * (1.0 + O.JitterPercent / 100.0 * Normal(Seed)),
            TimingPattern::Drift | TimingPattern::Motor => {
                let A = (-Delta / O.DriftTimescaleMs).exp();
                self.Drift = A * self.Drift + (1.0 - A * A).sqrt() * Normal(Seed);
                Ms = B
                    * (1.0
                        + O.JitterPercent / 100.0 * Normal(Seed)
                        + O.DriftPercent / 100.0 * self.Drift);
                if P.TimingPattern == TimingPattern::Motor {
                    let Motor = O.MotorVariationMs * Normal(Seed);
                    Ms += Motor - self.Motor;
                    self.Motor = Motor;
                }
            }
            TimingPattern::Personal if !O.Training.is_empty() => {
                if self.BlockLeft == 0 {
                    self.Personal = (RandomUnit(Seed) * O.Training.len() as f64) as usize;
                    self.BlockLeft = 8.min(O.Training.len());
                }
                let S = &O.Training[self.Personal];
                Ms = S.IntervalMs;
                Hold = S.HoldMs;
                self.Personal = (self.Personal + 1) % O.Training.len();
                self.BlockLeft -= 1;
            }
            _ => {}
        }
        Ms /= 1.0 - O.SlowdownPercent / 100.0 * (Elapsed / O.SlowdownSeconds).clamp(0.0, 1.0);
        if P.Random && !(P.Ramp && Elapsed < P.RampSeconds) {
            Ms = Ms.clamp(1000.0 / P.MaxCps, 1000.0 / P.MinCps);
        }
        Ms = Ms.clamp(1.0, 86400000.0);
        Hold = Hold.clamp(0.0, 200.0).min(Ms * 0.8);
        (
            Duration::from_secs_f64(Ms / 1000.0),
            Duration::from_secs_f64(Hold / 1000.0),
        )
    }
}
#[cfg(test)]
mod Tests {
    use super::*;
    fn Lag(S: &[f64]) -> f64 {
        let M = S.iter().sum::<f64>() / S.len() as f64;
        S.windows(2).map(|W| (W[0] - M) * (W[1] - M)).sum::<f64>()
            / S.iter().map(|X| (X - M).powi(2)).sum::<f64>()
    }
    #[test]
    fn MotorDifferencesAndDriftHaveDifferentSerialDependence() {
        for Pattern in [TimingPattern::Motor, TimingPattern::Drift] {
            let mut P = Profile {
                Random: true,
                MinCps: 1.0,
                MaxCps: 100.0,
                TimingPattern: Pattern,
                ..Profile::default()
            };
            P.Rhythm.JitterPercent = 0.0;
            P.Rhythm.DriftPercent = if Pattern == TimingPattern::Drift {
                3.0
            } else {
                0.0
            };
            P.Rhythm.MotorVariationMs = 5.0;
            let mut State = State::default();
            let mut Seed = 42;
            let S = (0..50000)
                .map(|I| {
                    State
                        .Delay(&P, Duration::from_millis(100), I as f64 * 0.1, &mut Seed)
                        .0
                        .as_secs_f64()
                })
                .collect::<Vec<_>>();
            let R = Lag(&S[500..]);
            if Pattern == TimingPattern::Motor {
                assert!((-0.53..-0.47).contains(&R), "{R}");
            } else {
                assert!((0.94..0.99).contains(&R), "{R}");
            }
        }
    }
    #[test]
    fn ValidationNeverChangesPersonalGeneration() {
        let mut P = Profile {
            Random: true,
            TimingPattern: TimingPattern::Personal,
            MinCps: 1.0,
            MaxCps: 100.0,
            ..Profile::default()
        };
        P.Rhythm.Training = (0..30)
            .map(|I| Sample {
                IntervalMs: 80.0 + I as f64,
                HoldMs: 20.0 + I as f64,
            })
            .collect();
        let mut Q = P.clone();
        Q.Rhythm.Validation = vec![
            Sample {
                IntervalMs: 999.0,
                HoldMs: 200.0
            };
            30
        ];
        let (mut A, mut B) = (State::default(), State::default());
        let (mut X, mut Y) = (55, 55);
        for _ in 0..1000 {
            let Pair = A.Delay(&P, Duration::from_millis(100), 0.0, &mut X);
            assert_eq!(Pair, B.Delay(&Q, Duration::from_millis(100), 0.0, &mut Y));
            assert!(P.Rhythm.Training.iter().any(|S| Pair
                == (
                    Duration::from_secs_f64(S.IntervalMs / 1000.0),
                    Duration::from_secs_f64(S.HoldMs / 1000.0)
                )));
        }
    }
    #[test]
    fn SlowdownIsOptionalAndStopsAtItsConfiguredAmount() {
        let mut P = Profile::default();
        P.Rhythm.SlowdownPercent = 50.0;
        P.Rhythm.SlowdownSeconds = 10.0;
        let mut State = State::default();
        let mut Seed = 1;
        for (Elapsed, Expected) in [(0.0, 100), (10.0, 200), (100.0, 200)] {
            assert_eq!(
                State
                    .Delay(&P, Duration::from_millis(100), Elapsed, &mut Seed)
                    .0,
                Duration::from_millis(Expected)
            );
        }
        P.Rhythm.SlowdownPercent = 0.0;
        assert_eq!(
            State
                .Delay(&P, Duration::from_millis(100), 100.0, &mut Seed)
                .0,
            Duration::from_millis(100)
        );
    }
    #[test]
    fn SettingsRoundTrip() {
        let O = Options::default();
        assert_eq!(Options::Decode(&O.Encode()).unwrap(), O);
        let mut Bad = O;
        Bad.JitterPercent = f64::NAN;
        assert!(Bad.Validate().is_err());
    }
    #[test]
    fn AllPatternsStayBoundedAndReleaseBeforeNextClick() {
        for Pattern in [
            TimingPattern::Bell,
            TimingPattern::Drift,
            TimingPattern::Motor,
            TimingPattern::Personal,
        ] {
            let mut P = Profile {
                Random: true,
                TimingPattern: Pattern,
                ..Profile::default()
            };
            P.Rhythm.Training = vec![
                Sample {
                    IntervalMs: 100.0,
                    HoldMs: 30.0
                };
                30
            ];
            let mut S = State::default();
            let mut Seed = 33;
            for _ in 0..10000 {
                let (D, H) = S.Delay(&P, Duration::from_millis(100), 20.0, &mut Seed);
                assert!(
                    D.as_secs_f64() >= 1.0 / P.MaxCps - 1e-9
                        && D.as_secs_f64() <= 1.0 / P.MinCps + 1e-9
                );
                assert!(H < D);
            }
        }
    }
}
