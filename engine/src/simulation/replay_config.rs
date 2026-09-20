//! Auditable replay configuration kept outside the simulation runtime state machine.

use std::collections::BTreeMap;

use crate::{execution::EmergencyExecutionPolicy, strategy::CalibrationState};

use super::runtime::SimulationPolicyVariant;

#[derive(Debug, Clone)]
pub struct ReplayConfig {
    pub price_scale: u32,
    pub quantity_scale: u32,
    pub entry_threshold_bps: i64,
    pub max_position: i64,
    pub requested_quantity: i64,
    pub max_mark_index_gap_bps: i64,
    pub max_anchor_age_ms: u64,
    pub fee_ppm: i64,
    pub emergency_execution: EmergencyExecutionPolicy,
    pub fee_schedule_source: String,
    pub realism: crate::backtest::realism::RealisticFillModel,
    pub strategy_variant: SimulationPolicyVariant,
    pub threshold_scale_ppm: i64,
    pub quote_reprice_min_interval_ms: u64,
    pub dynamic_capital_refresh_ms: u64,
    pub live_risk_gates: bool,
    pub funding_controller_enabled: bool,
    pub capital_usdt_ticks: Option<i64>,
    pub portfolio_drawdown_limits_bps: Option<(i64, i64)>,
    pub calibration_updates_enabled: bool,
    pub calibration_seeds: BTreeMap<String, CalibrationState>,
}

impl ReplayConfig {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.price_scale > 18
            || self.quantity_scale > 18
            || self.entry_threshold_bps < 0
            || self.max_position <= 0
            || self.requested_quantity <= 0
            || self.requested_quantity > self.max_position
            || self.max_mark_index_gap_bps < 0
            || self.max_anchor_age_ms == 0
            || self.fee_ppm < 0
            || self.fee_schedule_source.trim().is_empty()
            || self.threshold_scale_ppm <= 0
            || self.quote_reprice_min_interval_ms == 0
            || self.dynamic_capital_refresh_ms == 0
            || self.capital_usdt_ticks.is_some_and(|value| value <= 0)
        {
            return Err("invalid replay configuration");
        }
        if self
            .portfolio_drawdown_limits_bps
            .is_some_and(|(soft, hard)| soft < 0 || hard <= soft)
        {
            return Err("invalid replay drawdown limits");
        }
        Ok(())
    }
}
