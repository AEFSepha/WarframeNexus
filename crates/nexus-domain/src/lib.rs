//! UI-independent catalog, market and probability calculations.
pub mod acquisition;
pub mod builds;
pub mod catalog;
pub mod companion;
pub mod comparison;
pub mod editor;
pub mod editor_comparison;
mod editor_effects_ext;
pub mod farm;
pub mod foundry;
pub mod frame_rank;
pub mod live;
pub mod mastery;
pub mod planner_market;
pub mod prime_vault;
pub mod profile;
pub mod profile_csv;
pub mod relic;
pub mod relic_economy;
pub mod star_chart;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refinement {
    Intact,
    Exceptional,
    Flawless,
    Radiant,
}

impl Refinement {
    pub const ALL: [Self; 4] = [
        Self::Intact,
        Self::Exceptional,
        Self::Flawless,
        Self::Radiant,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Intact => "Intact",
            Self::Exceptional => "Exceptional",
            Self::Flawless => "Flawless",
            Self::Radiant => "Radiant",
        }
    }

    /// Three common, two uncommon, one rare. Avoid rounded percentages.
    pub fn probabilities(self) -> [f64; 6] {
        let (uncommon, rare) = match self {
            Self::Intact => (0.11, 0.02),
            Self::Exceptional => (0.13, 0.04),
            Self::Flawless => (0.17, 0.06),
            Self::Radiant => (0.20, 0.10),
        };
        let common = (1.0 - 2.0 * uncommon - rare) / 3.0;
        [common, common, common, uncommon, uncommon, rare]
    }

    pub fn traces(self) -> u32 {
        match self {
            Self::Intact => 0,
            Self::Exceptional => 25,
            Self::Flawless => 50,
            Self::Radiant => 100,
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum ProbabilityError {
    InvalidProbability,
    InvalidTarget,
}

/// Independent openings, including mixed relics/refinements. Empty input is 0%.
pub fn at_least_one(probabilities: &[f64]) -> Result<f64, ProbabilityError> {
    if probabilities
        .iter()
        .any(|p| !p.is_finite() || !(0.0..=1.0).contains(p))
    {
        return Err(ProbabilityError::InvalidProbability);
    }
    Ok(1.0 - probabilities.iter().map(|p| 1.0 - p).product::<f64>())
}

/// None means impossible or no finite number can guarantee the target.
pub fn attempts_for_target(p: f64, target: f64) -> Result<Option<u64>, ProbabilityError> {
    at_least_one(&[p])?;
    if !target.is_finite() || !(0.0..=1.0).contains(&target) {
        return Err(ProbabilityError::InvalidTarget);
    }
    if target == 0.0 {
        return Ok(Some(0));
    }
    if p == 1.0 {
        return Ok(Some(1));
    }
    if p == 0.0 || target == 1.0 {
        return Ok(None);
    }
    let attempts = ((-target).ln_1p() / (-p).ln_1p()).ceil();
    if !attempts.is_finite() || attempts >= u64::MAX as f64 {
        return Ok(None);
    }
    Ok(Some(attempts as u64))
}

pub mod editor_effects;

pub mod editor_helminth;
pub mod editor_upgrades;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distributions_sum_to_one() {
        for quality in Refinement::ALL {
            assert!((quality.probabilities().iter().sum::<f64>() - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn radiant_squad_and_mixed_relics() {
        assert!((at_least_one(&[0.1; 4]).unwrap() - 0.3439).abs() < 1e-12);
        assert!((at_least_one(&[0.02, 0.1]).unwrap() - 0.118).abs() < 1e-12);
        assert_eq!(at_least_one(&[]), Ok(0.0));
    }

    #[test]
    fn rejects_invalid_and_handles_boundaries() {
        for p in [f64::NAN, f64::INFINITY, -0.01, 1.01] {
            assert_eq!(
                at_least_one(&[p]),
                Err(ProbabilityError::InvalidProbability)
            );
        }
        assert_eq!(attempts_for_target(0.0, 0.9), Ok(None));
        assert_eq!(attempts_for_target(0.1, 1.0), Ok(None));
        assert_eq!(attempts_for_target(1.0, 1.0), Ok(Some(1)));
        assert_eq!(attempts_for_target(0.1, 0.0), Ok(Some(0)));
        assert_eq!(attempts_for_target(0.1, 0.9), Ok(Some(22)));
    }
}
