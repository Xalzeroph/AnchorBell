//! Typed contracts for funding-aware, queue-aware maker decisions.
//!
//! These values are deliberately independent from exchange clients and
//! persistence. They can be used by live, simulation, replay, and backtest paths.

use serde::Serialize;

use super::{PriceTicks, Quantity};

/// Funding event classification reported by the exchange.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FundingRateKind {
    Regular,
    Special,
    Unknown,
}

/// Whether the funding schedule is known for the current contract state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FundingScheduleStatus {
    Scheduled,
    NoEvent,
    Unknown,
}

/// Per-contract funding schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FundingSchedule {
    pub next_funding_at_ms: Option<u64>,
    pub funding_interval_hours: Option<u32>,
    pub estimated_rate_ppm: Option<i64>,
    pub rate_kind: FundingRateKind,
    pub status: FundingScheduleStatus,
    pub observed_at_ms: u64,
}

impl FundingSchedule {
    /// Builds a schedule from an exchange event. Missing next funding time
    /// remains unknown; callers must use no_event for an explicit
    /// no-settlement window.
    pub fn new(
        next_funding_at_ms: Option<u64>,
        funding_interval_hours: Option<u32>,
        estimated_rate_ppm: Option<i64>,
        rate_kind: FundingRateKind,
        observed_at_ms: u64,
    ) -> Option<Self> {
        let status = if next_funding_at_ms.is_some() {
            FundingScheduleStatus::Scheduled
        } else {
            FundingScheduleStatus::Unknown
        };
        Self::with_status(
            next_funding_at_ms,
            funding_interval_hours,
            estimated_rate_ppm,
            rate_kind,
            status,
            observed_at_ms,
        )
    }

    /// Builds an explicit no-event schedule, such as a verified weekend or
    /// exchange holiday window. It never synthesizes a future funding time.
    pub fn no_event(
        funding_interval_hours: Option<u32>,
        estimated_rate_ppm: Option<i64>,
        rate_kind: FundingRateKind,
        observed_at_ms: u64,
    ) -> Option<Self> {
        Self::with_status(
            None,
            funding_interval_hours,
            estimated_rate_ppm,
            rate_kind,
            FundingScheduleStatus::NoEvent,
            observed_at_ms,
        )
    }

    fn with_status(
        next_funding_at_ms: Option<u64>,
        funding_interval_hours: Option<u32>,
        estimated_rate_ppm: Option<i64>,
        rate_kind: FundingRateKind,
        status: FundingScheduleStatus,
        observed_at_ms: u64,
    ) -> Option<Self> {
        if let Some(next) = next_funding_at_ms {
            if next <= observed_at_ms {
                return None;
            }
        }
        if let Some(interval) = funding_interval_hours {
            if interval == 0 {
                return None;
            }
        }
        Some(Self {
            next_funding_at_ms,
            funding_interval_hours,
            estimated_rate_ppm,
            rate_kind,
            status,
            observed_at_ms,
        })
    }

    pub fn has_event(&self) -> bool {
        self.next_funding_at_ms.is_some()
    }

    pub fn is_within(&self, now_ms: u64, window_ms: u64) -> bool {
        self.next_funding_at_ms
            .is_some_and(|next| next >= now_ms && next - now_ms <= window_ms)
    }

    pub fn deadline(&self, window_ms: u64) -> Option<u64> {
        self.next_funding_at_ms
            .map(|next| next.saturating_sub(window_ms))
    }

    pub fn is_fresh_at(&self, now_ms: u64, max_age_ms: u64) -> bool {
        now_ms >= self.observed_at_ms && now_ms - self.observed_at_ms <= max_age_ms
    }
}

/// A probabilistic estimate of the queue around a maker order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueEstimate {
    pub price: PriceTicks,
    pub quantity_ahead: Quantity,
    pub quantity_ahead_lower: Quantity,
    pub quantity_ahead_upper: Quantity,
    pub confidence_bps: u16,
}

impl QueueEstimate {
    pub fn new(
        price: PriceTicks,
        quantity_ahead: Quantity,
        quantity_ahead_lower: Quantity,
        quantity_ahead_upper: Quantity,
        confidence_bps: u16,
    ) -> Option<Self> {
        if price.0 <= 0
            || quantity_ahead.0 < 0
            || quantity_ahead_lower.0 < 0
            || quantity_ahead_upper.0 < quantity_ahead_lower.0
            || quantity_ahead.0 < quantity_ahead_lower.0
            || quantity_ahead.0 > quantity_ahead_upper.0
            || confidence_bps > 10_000
        {
            return None;
        }
        Some(Self {
            price,
            quantity_ahead,
            quantity_ahead_lower,
            quantity_ahead_upper,
            confidence_bps,
        })
    }

    pub fn conservative_ahead(&self) -> Quantity {
        self.quantity_ahead_upper
    }
}

/// A bounded estimate used when point estimates are unsafe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfidenceInterval {
    pub lower: i64,
    pub estimate: i64,
    pub upper: i64,
    pub sample_count: u64,
    pub confidence_bps: u16,
}

impl ConfidenceInterval {
    pub fn new(
        lower: i64,
        estimate: i64,
        upper: i64,
        sample_count: u64,
        confidence_bps: u16,
    ) -> Option<Self> {
        if lower > estimate || estimate > upper || sample_count == 0 || confidence_bps > 10_000 {
            return None;
        }
        Some(Self {
            lower,
            estimate,
            upper,
            sample_count,
            confidence_bps,
        })
    }
}

/// Conservative economic value of one candidate maker order.
///
/// All *_ppm fields are parts-per-million of quote notional. Probability and
/// confidence are basis points in [0, 10_000].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConditionalOrderValue {
    pub gross_edge_ppm: ConfidenceInterval,
    pub fill_probability_bps: u16,
    pub confidence_bps: u16,
    pub cost_ppm: i64,
    pub inventory_penalty_ppm: i64,
    pub deadline_penalty_ppm: i64,
}

impl ConditionalOrderValue {
    pub fn new(
        gross_edge_ppm: ConfidenceInterval,
        fill_probability_bps: u16,
        confidence_bps: u16,
        cost_ppm: i64,
        inventory_penalty_ppm: i64,
        deadline_penalty_ppm: i64,
    ) -> Option<Self> {
        if fill_probability_bps > 10_000
            || confidence_bps > 10_000
            || cost_ppm < 0
            || inventory_penalty_ppm < 0
            || deadline_penalty_ppm < 0
        {
            return None;
        }
        Some(Self {
            gross_edge_ppm,
            fill_probability_bps,
            confidence_bps,
            cost_ppm,
            inventory_penalty_ppm,
            deadline_penalty_ppm,
        })
    }

    pub fn conservative_net_value_ppm(&self) -> i128 {
        let gross = i128::from(self.gross_edge_ppm.lower);
        let probability = i128::from(self.fill_probability_bps);
        let confidence = i128::from(self.confidence_bps);
        let expected_gross = gross * probability * confidence / 100_000_000;
        expected_gross
            - i128::from(self.cost_ppm)
            - i128::from(self.inventory_penalty_ppm)
            - i128::from(self.deadline_penalty_ppm)
    }

    pub fn is_admissible(&self, safety_margin_ppm: i64) -> bool {
        safety_margin_ppm >= 0 && self.conservative_net_value_ppm() > i128::from(safety_margin_ppm)
    }
}

/// Estimated ability to flatten a live position before a risk deadline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlattenFeasibility {
    pub now_ms: u64,
    pub deadline_ms: u64,
    pub estimated_time_to_flat_ms: u64,
    pub fillable_quantity: Quantity,
    pub target_quantity: Quantity,
    pub confidence_bps: u16,
    pub safety_buffer_ms: u64,
}

impl FlattenFeasibility {
    pub fn new(
        now_ms: u64,
        deadline_ms: u64,
        estimated_time_to_flat_ms: u64,
        fillable_quantity: Quantity,
        target_quantity: Quantity,
        confidence_bps: u16,
        safety_buffer_ms: u64,
    ) -> Option<Self> {
        if deadline_ms < now_ms
            || fillable_quantity.0 < 0
            || target_quantity.0 < 0
            || confidence_bps > 10_000
        {
            return None;
        }
        Some(Self {
            now_ms,
            deadline_ms,
            estimated_time_to_flat_ms,
            fillable_quantity,
            target_quantity,
            confidence_bps,
            safety_buffer_ms,
        })
    }

    pub fn deadline_slack_ms(&self) -> i128 {
        i128::from(self.deadline_ms)
            - i128::from(self.now_ms)
            - i128::from(self.estimated_time_to_flat_ms)
            - i128::from(self.safety_buffer_ms)
    }

    pub fn is_feasible(&self) -> bool {
        self.fillable_quantity.0 >= self.target_quantity.0 && self.deadline_slack_ms() >= 0
    }

    pub fn is_low_slack(&self, warning_ms: u64) -> bool {
        self.deadline_slack_ms() <= i128::from(warning_ms)
    }
}

/// The measured latency budget attached to a candidate quote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatencyBudget {
    pub market_to_decision_ms: u64,
    pub decision_to_serialize_ms: u64,
    pub serialize_to_exchange_ms: u64,
    pub exchange_ack_ms: u64,
    pub cancel_to_confirmation_ms: u64,
}

impl LatencyBudget {
    pub fn total_entry_ms(&self) -> u64 {
        self.market_to_decision_ms
            .saturating_add(self.decision_to_serialize_ms)
            .saturating_add(self.serialize_to_exchange_ms)
            .saturating_add(self.exchange_ack_ms)
    }

    pub fn is_edge_safe(&self, edge_bps: i64, latency_cost_bps: i64) -> bool {
        edge_bps > 0 && latency_cost_bps >= 0 && edge_bps > latency_cost_bps
    }
}

/// Markout observations retained for post-fill evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkoutObservation {
    pub fill_time_ms: u64,
    pub markout_100ms: Option<i64>,
    pub markout_1s: Option<i64>,
    pub markout_5s: Option<i64>,
    pub markout_30s: Option<i64>,
}

impl MarkoutObservation {
    pub fn is_complete(&self) -> bool {
        self.markout_100ms.is_some()
            && self.markout_1s.is_some()
            && self.markout_5s.is_some()
            && self.markout_30s.is_some()
    }
}

/// Versioned evidence controlling whether a model may affect policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelEvidence {
    pub dataset_digest: String,
    pub model_version: String,
    pub calibration_start_ms: u64,
    pub calibration_end_ms: u64,
    pub sample_count: u64,
    pub confidence: ConfidenceInterval,
    pub drift_detected: bool,
}

impl ModelEvidence {
    pub fn is_eligible(&self, now_ms: u64, max_data_age_ms: u64) -> bool {
        !self.dataset_digest.trim().is_empty()
            && !self.model_version.trim().is_empty()
            && self.calibration_start_ms < self.calibration_end_ms
            && self.calibration_end_ms <= now_ms
            && now_ms - self.calibration_end_ms <= max_data_age_ms
            && self.sample_count > 0
            && self.sample_count == self.confidence.sample_count
            && !self.drift_detected
    }
}

/// Data quality is explicit at every runtime boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DataQualityStatus {
    Fresh,
    Stale,
    Missing,
    Contradictory,
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latency_budget_and_markout_contracts_are_explicit() {
        let budget = LatencyBudget {
            market_to_decision_ms: 2,
            decision_to_serialize_ms: 3,
            serialize_to_exchange_ms: 4,
            exchange_ack_ms: 5,
            cancel_to_confirmation_ms: 6,
        };
        assert_eq!(budget.total_entry_ms(), 14);
        assert!(budget.is_edge_safe(20, 10));
        assert!(!budget.is_edge_safe(10, 10));

        let markout = MarkoutObservation {
            fill_time_ms: 10,
            markout_100ms: Some(1),
            markout_1s: Some(2),
            markout_5s: None,
            markout_30s: None,
        };
        assert!(!markout.is_complete());
    }

    #[test]
    fn model_evidence_and_data_quality_fail_closed() {
        let confidence = ConfidenceInterval::new(1, 2, 3, 10, 9_000).unwrap();
        let evidence = ModelEvidence {
            dataset_digest: "sha256:dataset".into(),
            model_version: "threshold-v1".into(),
            calibration_start_ms: 100,
            calibration_end_ms: 200,
            sample_count: 10,
            confidence,
            drift_detected: false,
        };

        assert!(evidence.is_eligible(250, 50));
        assert!(!evidence.is_eligible(251, 50));
        assert!(!ModelEvidence {
            sample_count: 11,
            ..evidence.clone()
        }
        .is_eligible(250, 50));
        assert!(!ModelEvidence {
            dataset_digest: "   ".into(),
            ..evidence.clone()
        }
        .is_eligible(250, 50));
        assert!(!evidence.is_eligible(199, 50));
        assert_eq!(DataQualityStatus::Unknown, DataQualityStatus::Unknown);
    }

    #[test]
    fn funding_schedule_is_symbol_specific_and_window_aware() {
        let schedule = FundingSchedule::new(
            Some(20_000),
            Some(8),
            Some(125),
            FundingRateKind::Regular,
            10_000,
        )
        .unwrap();

        assert!(schedule.has_event());
        assert!(schedule.is_within(15_000, 5_000));
        assert!(!schedule.is_within(15_001, 4_998));
        assert_eq!(schedule.deadline(5_000), Some(15_000));
        assert!(schedule.is_fresh_at(12_000, 2_000));
    }

    #[test]
    fn funding_schedule_rejects_expired_event_and_zero_interval() {
        assert!(
            FundingSchedule::new(Some(10), Some(8), None, FundingRateKind::Unknown, 10).is_none()
        );
        assert!(
            FundingSchedule::new(Some(20), Some(0), None, FundingRateKind::Unknown, 10).is_none()
        );
    }

    #[test]
    fn weekend_does_not_synthesize_a_funding_event() {
        let schedule = FundingSchedule::no_event(None, None, FundingRateKind::Unknown, 10).unwrap();

        assert!(!schedule.has_event());
        assert!(!schedule.is_within(10_000, 5_000));
        assert_eq!(schedule.deadline(5_000), None);
    }

    #[test]
    fn queue_estimate_uses_upper_bound_for_conservative_decisions() {
        let queue = QueueEstimate::new(
            PriceTicks(100),
            Quantity(10),
            Quantity(5),
            Quantity(20),
            7_500,
        )
        .unwrap();

        assert_eq!(queue.conservative_ahead(), Quantity(20));
        assert!(QueueEstimate::new(
            PriceTicks(100),
            Quantity(10),
            Quantity(20),
            Quantity(10),
            7_500
        )
        .is_none());
    }

    #[test]
    fn conditional_order_value_requires_conservative_positive_edge() {
        let edge = ConfidenceInterval::new(1_000, 1_500, 2_000, 100, 9_000).unwrap();
        let value = ConditionalOrderValue::new(edge, 8_000, 9_000, 50, 20, 10).unwrap();

        assert!(value.conservative_net_value_ppm() > 0);
        assert!(value.is_admissible(1));
        assert!(!value.is_admissible(10_000));
    }

    #[test]
    fn conditional_order_value_rejects_negative_costs() {
        let edge = ConfidenceInterval::new(1, 2, 3, 1, 5_000).unwrap();
        assert!(ConditionalOrderValue::new(edge, 1_000, 1_000, -1, 0, 0).is_none());
    }

    #[test]
    fn flatten_feasibility_models_time_and_quantity() {
        let feasible =
            FlattenFeasibility::new(1_000, 10_000, 5_000, Quantity(10), Quantity(8), 9_000, 500)
                .unwrap();

        assert_eq!(feasible.deadline_slack_ms(), 3_500);
        assert!(feasible.is_feasible());
        assert!(!feasible.is_low_slack(1_000));
    }

    #[test]
    fn flatten_feasibility_rejects_when_deadline_is_past() {
        assert!(FlattenFeasibility::new(
            10_000,
            9_000,
            1_000,
            Quantity(10),
            Quantity(10),
            9_000,
            0
        )
        .is_none());
    }
}
