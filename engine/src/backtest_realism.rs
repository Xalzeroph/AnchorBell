use crate::backtest::{FillDecision, MakerQuote, TopOfBook};
use crate::execution::Side;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LatencyModel {
    pub market_to_decision_ms: u64,
    pub decision_to_exchange_ms: u64,
    pub cancel_to_exchange_ms: u64,
}

impl LatencyModel {
    pub const fn total_entry_ms(self) -> u64 {
        self.market_to_decision_ms
            .saturating_add(self.decision_to_exchange_ms)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct QueueModel {
    pub visible_ahead: i64,
    pub trade_through: i64,
}

impl QueueModel {
    pub fn fill_quantity(self, quote: MakerQuote, book: TopOfBook, aggressed_quantity: i64) -> i64 {
        let quoted_level = match quote.side {
            Side::Buy => book.bid_price_ticks,
            Side::Sell => book.ask_price_ticks,
        };
        if quote.price_ticks <= 0
            || book.bid_price_ticks <= 0
            || book.ask_price_ticks < book.bid_price_ticks
            || quote.price_ticks != quoted_level
            || self.visible_ahead < 0
            || self.trade_through < 0
        {
            return 0;
        }
        let required_ahead = self.visible_ahead.saturating_add(self.trade_through);
        if aggressed_quantity <= required_ahead {
            return 0;
        }
        let available = aggressed_quantity - required_ahead;
        let displayed = match quote.side {
            Side::Buy => book.bid_quantity,
            Side::Sell => book.ask_quantity,
        };
        available.min(displayed).min(quote.quantity).max(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CostModel {
    pub maker_fee_numerator: i64,
    pub fee_denominator: i64,
    pub funding_ticks: i64,
}

impl CostModel {
    pub fn fee_ticks(self, notional_ticks: i64) -> i64 {
        if self.maker_fee_numerator < 0 || self.fee_denominator <= 0 || notional_ticks < 0 {
            return i64::MAX;
        }
        let fee = i128::from(notional_ticks) * i128::from(self.maker_fee_numerator)
            / i128::from(self.fee_denominator);
        fee.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }

    pub fn net_ticks(self, gross_ticks: i64, notional_ticks: i64) -> i64 {
        gross_ticks
            .saturating_sub(self.fee_ticks(notional_ticks))
            .saturating_sub(self.funding_ticks)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RealisticFillModel {
    pub queue: QueueModel,
    pub latency: LatencyModel,
}

impl RealisticFillModel {
    pub fn evaluate_after_latency(
        self,
        quote: MakerQuote,
        book: TopOfBook,
        aggressed_quantity: i64,
    ) -> FillDecision {
        let quantity = self.queue.fill_quantity(quote, book, aggressed_quantity);
        if quantity <= 0 {
            FillDecision::NoFill
        } else {
            FillDecision::Fill { quantity }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_position_reduces_visible_fill() {
        let model = RealisticFillModel {
            queue: QueueModel {
                visible_ahead: 5,
                trade_through: 0,
            },
            latency: LatencyModel {
                market_to_decision_ms: 2,
                decision_to_exchange_ms: 3,
                cancel_to_exchange_ms: 4,
            },
        };
        let decision = model.evaluate_after_latency(
            MakerQuote {
                side: Side::Buy,
                price_ticks: 100,
                quantity: 10,
            },
            TopOfBook {
                bid_price_ticks: 100,
                ask_price_ticks: 101,
                bid_quantity: 7,
                ask_quantity: 8,
            },
            9,
        );
        assert_eq!(decision, FillDecision::Fill { quantity: 4 });
        assert_eq!(model.latency.total_entry_ms(), 5);
    }

    #[test]
    fn trade_through_is_added_to_queue_ahead() {
        let model = QueueModel {
            visible_ahead: 5,
            trade_through: 2,
        };
        let fill = model.fill_quantity(
            MakerQuote {
                side: Side::Buy,
                price_ticks: 100,
                quantity: 10,
            },
            TopOfBook {
                bid_price_ticks: 100,
                ask_price_ticks: 101,
                bid_quantity: 10,
                ask_quantity: 10,
            },
            8,
        );
        assert_eq!(fill, 1);
    }

    #[test]
    fn queue_model_rejects_quotes_outside_the_visible_level() {
        let book = TopOfBook {
            bid_price_ticks: 100,
            ask_price_ticks: 102,
            bid_quantity: 10,
            ask_quantity: 10,
        };
        let fill = QueueModel::default().fill_quantity(
            MakerQuote {
                side: Side::Buy,
                price_ticks: 99,
                quantity: 5,
            },
            book,
            10,
        );
        assert_eq!(fill, 0);
    }

    #[test]
    fn queue_model_rejects_negative_queue_evidence() {
        let book = TopOfBook {
            bid_price_ticks: 100,
            ask_price_ticks: 101,
            bid_quantity: 10,
            ask_quantity: 10,
        };
        let quote = MakerQuote {
            side: Side::Buy,
            price_ticks: 100,
            quantity: 5,
        };
        for queue in [
            QueueModel {
                visible_ahead: -1,
                trade_through: 0,
            },
            QueueModel {
                visible_ahead: 0,
                trade_through: -1,
            },
        ] {
            assert_eq!(queue.fill_quantity(quote, book, 10), 0);
        }
    }

    #[test]
    fn cost_model_subtracts_fee_and_funding() {
        let model = CostModel {
            maker_fee_numerator: 1,
            fee_denominator: 1000,
            funding_ticks: 2,
        };
        assert_eq!(model.net_ticks(20, 1000), 17);
    }

    #[test]
    fn fee_model_does_not_saturate_before_division() {
        let model = CostModel {
            maker_fee_numerator: 2,
            fee_denominator: 2,
            funding_ticks: 0,
        };
        assert_eq!(model.fee_ticks(i64::MAX), i64::MAX);
    }

    #[test]
    fn fee_model_rejects_negative_notional() {
        let model = CostModel {
            maker_fee_numerator: 1,
            fee_denominator: 1_000,
            funding_ticks: 0,
        };
        assert_eq!(model.fee_ticks(-1), i64::MAX);
    }

    #[test]
    fn fee_model_rejects_negative_fee_rates() {
        let model = CostModel {
            maker_fee_numerator: -1,
            fee_denominator: 1_000,
            funding_ticks: 0,
        };
        assert_eq!(model.fee_ticks(1_000), i64::MAX);
    }
}
