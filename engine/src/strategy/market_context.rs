#[derive(Debug, Clone, Copy)]
pub struct MarketContext {
    pub index_price: i64,
    pub best_bid: i64,
    pub best_ask: i64,
    pub inventory: i64,
    pub imbalance_bps: i64,
}

impl MarketContext {
    pub fn mid_price(&self) -> i64 {
        let midpoint =
            i128::from(self.best_bid) + (i128::from(self.best_ask) - i128::from(self.best_bid)) / 2;
        midpoint.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }

    pub fn spread(&self) -> i64 {
        (i128::from(self.best_ask) - i128::from(self.best_bid))
            .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }

    pub fn deviation_bps(&self) -> i64 {
        if self.index_price <= 0
            || self.best_bid <= 0
            || self.best_ask < self.best_bid
        {
            return 0;
        }

        ((i128::from(self.mid_price()) - i128::from(self.index_price)) * 10_000
            / i128::from(self.index_price))
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::MarketContext;

    #[test]
    fn market_context_math_does_not_overflow() {
        let context = MarketContext {
            index_price: i64::MAX,
            best_bid: i64::MAX - 2,
            best_ask: i64::MAX,
            inventory: 0,
            imbalance_bps: 0,
        };
        assert_eq!(context.mid_price(), i64::MAX - 1);
        assert_eq!(context.spread(), 2);
        assert_eq!(context.deviation_bps(), 0);
    }

    #[test]
    fn invalid_market_context_has_no_deviation_signal() {
        let context = MarketContext {
            index_price: 100,
            best_bid: 102,
            best_ask: 101,
            inventory: 0,
            imbalance_bps: 0,
        };
        assert_eq!(context.deviation_bps(), 0);
    }
}
