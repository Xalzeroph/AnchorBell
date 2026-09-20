#[derive(Debug, Clone, Copy)]
pub struct QuoteContext {
    pub fair_price: i64,
    pub spread: i64,
    pub imbalance_bps: i64,
    pub inventory: i64,
}

#[derive(Debug, Clone, Copy)]
pub struct MakerQuote {
    pub bid: i64,
    pub ask: i64,
}

#[derive(Debug, Clone, Copy)]
pub struct QuoteEngine {
    pub inventory_limit: i64,
    pub inventory_skew_bps: i64,
}

impl QuoteEngine {
    pub fn new(inventory_limit: i64, inventory_skew_bps: i64) -> Self {
        Self {
            inventory_limit,
            inventory_skew_bps,
        }
    }

    #[inline]
    pub fn quote(&self, ctx: QuoteContext) -> Option<MakerQuote> {
        if self.inventory_limit <= 0
            || self.inventory_skew_bps < 0
            || ctx.fair_price <= 0
            || ctx.spread <= 0
            || ctx.imbalance_bps.unsigned_abs() > 10_000
            || ctx.inventory.unsigned_abs() > self.inventory_limit as u64
        {
            return None;
        }
        let micro_adjustment = i128::from(ctx.imbalance_bps / 10);
        let inventory_limit = i128::from(self.inventory_limit);
        let inventory_adjustment =
            i128::from(ctx.inventory) * i128::from(self.inventory_skew_bps) / inventory_limit;

        let center = i128::from(ctx.fair_price) + micro_adjustment - inventory_adjustment;
        let half_spread = i128::from(ctx.spread.max(2).saturating_add(1) / 2);

        let bid = i64::try_from(center - half_spread).ok()?;
        let ask = i64::try_from(center + half_spread).ok()?;
        (bid > 0 && ask > bid).then_some(MakerQuote { bid, ask })
    }
}

#[cfg(test)]
mod tests {
    use super::{QuoteContext, QuoteEngine};

    #[test]
    fn keeps_a_minimum_two_tick_symmetric_quote_width() {
        let quote = QuoteEngine::new(100, 100)
            .quote(QuoteContext {
                fair_price: 100,
                spread: 1,
                imbalance_bps: 0,
                inventory: 0,
            })
            .unwrap();
        assert_eq!((quote.bid, quote.ask), (99, 101));
    }

    #[test]
    fn applies_inventory_skew_without_overflow() {
        let quote = QuoteEngine::new(100, 100)
            .quote(QuoteContext {
                fair_price: 100,
                spread: 4,
                imbalance_bps: 0,
                inventory: 50,
            })
            .unwrap();
        assert_eq!((quote.bid, quote.ask), (48, 52));

        let extreme = QuoteEngine::new(i64::MAX, i64::MAX).quote(QuoteContext {
            fair_price: i64::MAX,
            spread: i64::MAX,
            imbalance_bps: i64::MAX,
            inventory: i64::MAX,
        });
        assert!(extreme.is_none());
    }

    #[test]
    fn invalid_quote_context_fails_closed() {
        let engine = QuoteEngine::new(100, 100);
        assert!(engine
            .quote(QuoteContext {
                fair_price: 100,
                spread: 2,
                imbalance_bps: 0,
                inventory: 101,
            })
            .is_none());
        assert!(QuoteEngine::new(0, 100)
            .quote(QuoteContext {
                fair_price: 100,
                spread: 2,
                imbalance_bps: 0,
                inventory: 0,
            })
            .is_none());
    }
}
