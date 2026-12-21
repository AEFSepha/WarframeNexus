//! Personal costs for one claimed reward per run, even in a mixed squad.
use crate::relic::ExpectedValue;

/// Blank means unknown. A stored/owned relic is free only after an explicit zero.
pub fn parse_amount(text: &str, time: bool) -> Result<Option<f64>, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let value = text
        .replace(',', ".")
        .parse::<f64>()
        .map_err(|_| "Введи число; десятичная часть — через точку или запятую")?;
    if !value.is_finite() || value < 0. || value > if time { 1440. } else { 1_000_000_000. } {
        return Err(if time {
            "Время должно быть от 0 до 1440 минут"
        } else {
            "Стоимость должна быть от 0 до 1 000 000 000 платины"
        });
    }
    if time && value == 0. {
        return Err("Время одного захода должно быть больше нуля");
    }
    Ok(Some(value))
}

#[derive(Debug)]
pub struct Projection {
    pub gross_total: f64,
    pub cost_per_run: Option<f64>,
    pub cost_total: Option<f64>,
    pub net_per_run: Option<f64>,
    pub net_total: Option<f64>,
    pub gross_per_hour: Option<f64>,
    pub net_per_hour: Option<f64>,
    pub minutes_total: Option<f64>,
    pub traces_total: u64,
    pub complete: bool,
}
pub fn project(
    ev: &ExpectedValue,
    relic_cost: Option<f64>,
    other_cost: Option<f64>,
    minutes: Option<f64>,
    runs: u32,
    own_traces: u32,
) -> Result<Projection, &'static str> {
    if runs == 0
        || !ev.lower_bound.is_finite()
        || ev.lower_bound < 0.
        || [relic_cost, other_cost]
            .into_iter()
            .flatten()
            .any(|n| !n.is_finite() || n < 0.)
        || minutes.is_some_and(|n| !n.is_finite() || n <= 0.)
    {
        return Err("Некорректные данные расчёта затрат");
    }
    let count = f64::from(runs);
    let cost_per_run = relic_cost.zip(other_cost).map(|(a, b)| a + b);
    let net_per_run = cost_per_run.map(|cost| ev.lower_bound - cost);
    let result = Projection {
        gross_total: ev.lower_bound * count,
        cost_per_run,
        cost_total: cost_per_run.map(|n| n * count),
        net_per_run,
        net_total: net_per_run.map(|n| n * count),
        gross_per_hour: minutes.map(|m| ev.lower_bound / m * 60.),
        net_per_hour: net_per_run.zip(minutes).map(|(n, m)| n / m * 60.),
        minutes_total: minutes.map(|m| m * count),
        traces_total: u64::from(own_traces) * u64::from(runs),
        complete: ev.complete,
    };
    if !result.gross_total.is_finite()
        || [
            result.cost_per_run,
            result.cost_total,
            result.net_per_run,
            result.net_total,
            result.gross_per_hour,
            result.net_per_hour,
            result.minutes_total,
        ]
        .into_iter()
        .flatten()
        .any(|n| !n.is_finite())
    {
        return Err("Значения слишком велики для расчёта");
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relic::best_reward_ev;
    fn ev() -> ExpectedValue {
        best_reward_ev(&[
            vec![(0.5, Some(0.)), (0.5, Some(10.))],
            vec![(0.75, Some(2.)), (0.25, Some(20.))],
        ])
        .unwrap()
    }
    #[test]
    fn mixed_squad_claims_one_reward_and_pays_only_personal_costs() {
        let p = project(&ev(), Some(3.), Some(0.5), Some(5.), 10, 100).unwrap();
        assert_eq!(p.gross_total, 95.);
        assert_eq!(p.cost_total, Some(35.));
        assert_eq!(p.net_per_run, Some(6.));
        assert_eq!(p.net_total, Some(60.));
        assert_eq!(p.net_per_hour, Some(72.));
        assert_eq!(p.minutes_total, Some(50.));
        assert_eq!(p.traces_total, 1000);
        assert!(p.complete);
    }
    #[test]
    fn missing_prices_preserve_a_negative_lower_bound() {
        let e = best_reward_ev(&[vec![(0.5, Some(4.)), (0.5, None)]]).unwrap();
        let p = project(&e, Some(10.), Some(0.), Some(2.), 5, 25).unwrap();
        assert!(!p.complete);
        assert_eq!(p.net_per_run, Some(-8.));
        assert_eq!(p.net_total, Some(-40.));
        assert_eq!(p.net_per_hour, Some(-240.));
    }
    #[test]
    fn unknown_cost_is_not_free_and_unknown_time_does_not_invent_a_rate() {
        let p = project(&ev(), None, Some(0.), None, 1, 0).unwrap();
        assert_eq!(p.gross_total, 9.5);
        assert_eq!(p.cost_total, None);
        assert_eq!(p.net_total, None);
        assert_eq!(p.gross_per_hour, None);
        let p = project(&ev(), Some(0.), Some(0.), None, 1, 0).unwrap();
        assert_eq!(p.net_total, Some(9.5));
        assert_eq!(p.net_per_hour, None);
    }
    #[test]
    fn losses_are_not_clamped_and_hours_use_minutes() {
        let p = project(&ev(), Some(12.), Some(0.), Some(10.), 20, 0).unwrap();
        assert_eq!(p.net_total, Some(-50.));
        assert_eq!(p.net_per_hour, Some(-15.));
        assert_eq!(p.gross_per_hour, Some(57.));
    }
    #[test]
    fn invalid_numbers_zero_time_and_overflow_are_rejected() {
        for n in [-1., f64::NAN, f64::INFINITY] {
            assert!(project(&ev(), Some(n), Some(0.), None, 1, 0).is_err());
            assert!(project(&ev(), Some(0.), Some(0.), Some(n), 1, 0).is_err());
        }
        assert!(project(&ev(), Some(0.), Some(0.), Some(0.), 1, 0).is_err());
        assert!(project(&ev(), Some(f64::MAX), Some(f64::MAX), None, 2, 0).is_err());
        assert!(project(&ev(), Some(0.), Some(0.), None, 0, 0).is_err());
    }
    #[test]
    fn manual_input_distinguishes_blank_zero_and_invalid() {
        assert_eq!(parse_amount("  ", false), Ok(None));
        assert_eq!(parse_amount("0", false), Ok(Some(0.)));
        assert_eq!(parse_amount(" 2,5 ", false), Ok(Some(2.5)));
        for text in ["NaN", "inf", "-1", "1e99", "abc"] {
            assert!(parse_amount(text, false).is_err());
        }
        assert!(parse_amount("0", true).is_err());
        assert!(parse_amount("1441", true).is_err());
    }
}
