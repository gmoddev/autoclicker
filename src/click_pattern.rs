//! Bounded synthetic timing variation. This is not a fitted human motor model.
use crate::RandomUnit;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(u8)]
pub enum TimingPattern {
    #[default]
    Independent = 0,
    Correlated = 1,
    Bell = 2,
    Drift = 3,
    Motor = 4,
    Personal = 5,
}
impl TimingPattern {
    pub fn FromIndex(I: usize) -> Self {
        match I {
            1 => Self::Correlated,
            2 => Self::Bell,
            3 => Self::Drift,
            4 => Self::Motor,
            5 => Self::Personal,
            _ => Self::Independent,
        }
    }
}

#[derive(Default)]
pub struct PatternSampler {
    Previous: Option<f64>,
}
impl PatternSampler {
    pub fn Next(&mut self, Pattern: TimingPattern, Memory: f64, Seed: &mut u64) -> f64 {
        let Innovation = RandomUnit(Seed);
        if !matches!(
            Pattern,
            TimingPattern::Independent | TimingPattern::Correlated
        ) {
            return 0.5;
        }
        if Pattern == TimingPattern::Independent {
            return Innovation;
        }
        let Memory = if Memory.is_finite() {
            Memory.clamp(0.0, 0.95)
        } else {
            0.0
        };
        let Unit = self
            .Previous
            .map_or(Innovation, |Previous| {
                Memory * Previous + (1.0 - Memory) * Innovation
            })
            .clamp(0.0, 1.0);
        self.Previous = Some(Unit);
        Unit
    }
}

#[cfg(test)]
mod Tests {
    use super::*;
    fn Correlation(Values: &[f64]) -> f64 {
        let Mean = Values.iter().sum::<f64>() / Values.len() as f64;
        let Variance = Values.iter().map(|X| (X - Mean).powi(2)).sum::<f64>();
        Values
            .windows(2)
            .map(|W| (W[0] - Mean) * (W[1] - Mean))
            .sum::<f64>()
            / Variance
    }
    #[test]
    fn ZeroMemoryMatchesExistingRandomnessExactly() {
        let (mut A, mut B) = (71, 71);
        let mut Sampler = PatternSampler::default();
        for _ in 0..10000 {
            assert_eq!(
                Sampler.Next(TimingPattern::Correlated, 0.0, &mut A),
                RandomUnit(&mut B)
            );
        }
    }
    #[test]
    fn CorrelatedSequenceHasMemoryWithoutEscapingBounds() {
        let mut Seed = 71;
        let mut Sampler = PatternSampler::default();
        let Values = (0..50000)
            .map(|_| Sampler.Next(TimingPattern::Correlated, 0.8, &mut Seed))
            .collect::<Vec<_>>();
        assert!(Values.iter().all(|U| (0.0..=1.0).contains(U)));
        assert!((Values.iter().sum::<f64>() / Values.len() as f64 - 0.5).abs() < 0.02);
        assert!((0.75..0.85).contains(&Correlation(&Values)));
        let Mean = Values.iter().sum::<f64>() / Values.len() as f64;
        let Variance = Values.iter().map(|X| (X - Mean).powi(2)).sum::<f64>() / Values.len() as f64;
        let ExpectedVariance = (1.0 - 0.8) / (1.0 + 0.8) / 12.0;
        assert!((Variance / ExpectedVariance - 1.0).abs() < 0.08);
        eprintln!("[PulseClick:TimingPattern] 50000 seeded samples: mean={Mean:.4}, variance={Variance:.6}, lag1={:.4}, expected variance={ExpectedVariance:.6}",Correlation(&Values));
        let Independent = (0..50000)
            .map(|_| Sampler.Next(TimingPattern::Independent, 0.8, &mut Seed))
            .collect::<Vec<_>>();
        assert!(Correlation(&Independent).abs() < 0.03);
    }
    #[test]
    fn NewSessionsResetPatternState() {
        let (mut A, mut B) = (99, 99);
        let mut First = PatternSampler::default();
        let mut Second = PatternSampler::default();
        for _ in 0..100 {
            assert_eq!(
                First.Next(TimingPattern::Correlated, 0.95, &mut A),
                Second.Next(TimingPattern::Correlated, 0.95, &mut B)
            );
        }
        let mut Fresh = PatternSampler::default();
        let Expected = RandomUnit(&mut B);
        assert_eq!(
            Fresh.Next(TimingPattern::Correlated, 0.95, &mut A),
            Expected
        );
    }
}
