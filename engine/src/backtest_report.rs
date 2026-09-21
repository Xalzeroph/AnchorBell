#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BacktestReport {
    pub event_count: u64,
    pub fill_count: u64,
    pub filled_quantity: i64,
    pub fees_ticks: i64,
    pub realized_pnl_ticks: i64,
    pub peak_absolute_position: i64,
    pub rejected_entries: u64,
}

impl BacktestReport {
    pub fn record_event(&mut self) -> bool {
        let Some(event_count) = self.event_count.checked_add(1) else {
            return false;
        };
        self.event_count = event_count;
        true
    }

    pub fn record_fill(&mut self, quantity: i64, fee_ticks: i64, pnl_ticks: i64) -> bool {
        if quantity <= 0 || fee_ticks < 0 {
            return false;
        }
        let Some(fill_count) = self.fill_count.checked_add(1) else {
            return false;
        };
        let Some(filled_quantity) = self.filled_quantity.checked_add(quantity) else {
            return false;
        };
        let Some(fees_ticks) = self.fees_ticks.checked_add(fee_ticks) else {
            return false;
        };
        let Some(realized_pnl_ticks) = self.realized_pnl_ticks.checked_add(pnl_ticks) else {
            return false;
        };
        self.fill_count = fill_count;
        self.filled_quantity = filled_quantity;
        self.fees_ticks = fees_ticks;
        self.realized_pnl_ticks = realized_pnl_ticks;
        true
    }

    pub fn record_position(&mut self, position: i64) {
        let absolute = position.checked_abs().unwrap_or(i64::MAX);
        self.peak_absolute_position = self.peak_absolute_position.max(absolute);
    }

    pub fn record_rejected_entry(&mut self) -> bool {
        let Some(rejected_entries) = self.rejected_entries.checked_add(1) else {
            return false;
        };
        self.rejected_entries = rejected_entries;
        true
    }

    pub fn net_pnl_ticks(&self) -> i64 {
        self.realized_pnl_ticks.saturating_sub(self.fees_ticks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_aggregates_fills_and_fees() {
        let mut report = BacktestReport::default();
        assert!(report.record_event());
        assert!(report.record_fill(3, 2, 10));
        report.record_position(-8);
        assert!(report.record_rejected_entry());
        assert_eq!(report.event_count, 1);
        assert_eq!(report.fill_count, 1);
        assert_eq!(report.net_pnl_ticks(), 8);
        assert_eq!(report.peak_absolute_position, 8);
        assert_eq!(report.rejected_entries, 1);
    }

    #[test]
    fn invalid_or_overflowing_fills_do_not_mutate_the_report() {
        let mut report = BacktestReport::default();
        assert!(!report.record_fill(0, 1, 1));
        assert!(!report.record_fill(1, -1, 1));
        report.filled_quantity = i64::MAX;
        let before = report;
        assert!(!report.record_fill(1, 1, 1));
        assert_eq!(report, before);
    }

    #[test]
    fn exhausted_evidence_counters_fail_without_reusing_values() {
        let mut report = BacktestReport {
            event_count: u64::MAX,
            rejected_entries: u64::MAX,
            ..BacktestReport::default()
        };
        assert!(!report.record_event());
        assert!(!report.record_rejected_entry());
        assert_eq!(report.event_count, u64::MAX);
        assert_eq!(report.rejected_entries, u64::MAX);
    }
}
