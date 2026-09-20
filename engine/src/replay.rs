#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoricalMarketEvent {
    BookTicker {
        event_time_ms: i64,
        symbol: String,
        bid_price_ticks: i64,
        bid_quantity: i64,
        ask_price_ticks: i64,
        ask_quantity: i64,
    },
    MarkPrice {
        event_time_ms: i64,
        symbol: String,
        mark_price_ticks: i64,
        index_price_ticks: i64,
        next_funding_time_ms: u64,
        latest_funding_rate_e8: Option<i64>,
    },
    AggTrade {
        event_time_ms: i64,
        trade_time_ms: i64,
        symbol: String,
        aggregate_trade_id: u64,
        price_ticks: i64,
        quantity: i64,
        buyer_is_maker: bool,
    },
    DepthUpdate {
        event_time_ms: i64,
        transaction_time_ms: i64,
        symbol: String,
        first_update_id: u64,
        final_update_id: u64,
        previous_final_update_id: Option<u64>,
        bids: Vec<(i64, i64)>,
        asks: Vec<(i64, i64)>,
    },
    Anchor {
        effective_at_ms: i64,
        symbol: String,
        close_price_ticks: i64,
    },
}

impl HistoricalMarketEvent {
    pub fn timestamp_ms(&self) -> i64 {
        match self {
            Self::BookTicker { event_time_ms, .. }
            | Self::MarkPrice { event_time_ms, .. }
            | Self::AggTrade { event_time_ms, .. }
            | Self::DepthUpdate { event_time_ms, .. } => *event_time_ms,
            Self::Anchor {
                effective_at_ms, ..
            } => *effective_at_ms,
        }
    }

    pub fn from_binance(event: crate::market::binance::BinanceMarketEvent) -> Self {
        match event {
            crate::market::binance::BinanceMarketEvent::BookTicker(ticker) => Self::BookTicker {
                event_time_ms: ticker.event_time_ms as i64,
                symbol: ticker.symbol,
                bid_price_ticks: ticker.bid_price.0,
                bid_quantity: ticker.bid_quantity.0,
                ask_price_ticks: ticker.ask_price.0,
                ask_quantity: ticker.ask_quantity.0,
            },
            crate::market::binance::BinanceMarketEvent::MarkPrice(mark) => Self::MarkPrice {
                event_time_ms: mark.event_time_ms as i64,
                symbol: mark.symbol,
                mark_price_ticks: mark.mark_price.0,
                index_price_ticks: mark.index_price.0,
                next_funding_time_ms: mark.next_funding_time_ms,
                latest_funding_rate_e8: mark.latest_funding_rate_e8,
            },
            crate::market::binance::BinanceMarketEvent::AggTrade(trade) => Self::AggTrade {
                event_time_ms: trade.event_time_ms as i64,
                trade_time_ms: trade.trade_time_ms as i64,
                symbol: trade.symbol,
                aggregate_trade_id: trade.aggregate_trade_id,
                price_ticks: trade.price.0,
                quantity: trade.quantity.0,
                buyer_is_maker: trade.buyer_is_maker,
            },
            crate::market::binance::BinanceMarketEvent::DepthUpdate(depth) => Self::DepthUpdate {
                event_time_ms: depth.event_time_ms as i64,
                transaction_time_ms: depth.transaction_time_ms as i64,
                symbol: depth.symbol,
                first_update_id: depth.first_update_id,
                final_update_id: depth.final_update_id,
                previous_final_update_id: depth.previous_final_update_id,
                bids: depth
                    .bids
                    .into_iter()
                    .map(|level| (level.price.0, level.quantity.0))
                    .collect(),
                asks: depth
                    .asks
                    .into_iter()
                    .map(|level| (level.price.0, level.quantity.0))
                    .collect(),
            },
        }
    }
}

pub trait ReplaySink {
    fn on_event(&mut self, event: &HistoricalMarketEvent);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayError {
    InvalidTimestamp { current_ms: i64 },
    InvalidPayload,
    OutOfOrder { previous_ms: i64, current_ms: i64 },
    InvalidMarketMessage(crate::market::binance::ParseError),
}

impl HistoricalMarketEvent {
    fn validate(&self) -> Result<(), ReplayError> {
        let valid_symbol = |symbol: &str| !symbol.trim().is_empty() && symbol.trim() == symbol;
        let valid = match self {
            Self::BookTicker {
                symbol,
                bid_price_ticks,
                bid_quantity,
                ask_price_ticks,
                ask_quantity,
                ..
            } => {
                valid_symbol(symbol)
                    && *bid_price_ticks > 0
                    && *ask_price_ticks > *bid_price_ticks
                    && *bid_quantity >= 0
                    && *ask_quantity >= 0
            }
            Self::MarkPrice {
                symbol,
                mark_price_ticks,
                index_price_ticks,
                ..
            } => valid_symbol(symbol) && *mark_price_ticks > 0 && *index_price_ticks > 0,
            Self::AggTrade {
                event_time_ms,
                trade_time_ms,
                symbol,
                price_ticks,
                quantity,
                ..
            } => {
                valid_symbol(symbol)
                    && *trade_time_ms >= 0
                    && *trade_time_ms <= *event_time_ms
                    && *price_ticks > 0
                    && *quantity > 0
            }
            Self::DepthUpdate {
                event_time_ms,
                transaction_time_ms,
                symbol,
                first_update_id,
                final_update_id,
                bids,
                asks,
                ..
            } => {
                valid_symbol(symbol)
                    && *transaction_time_ms >= 0
                    && *transaction_time_ms <= *event_time_ms
                    && *first_update_id <= *final_update_id
                    && bids
                        .iter()
                        .chain(asks)
                        .all(|(price, quantity)| *price > 0 && *quantity >= 0)
            }
            Self::Anchor {
                symbol,
                close_price_ticks,
                ..
            } => valid_symbol(symbol) && *close_price_ticks > 0,
        };
        if valid {
            Ok(())
        } else {
            Err(ReplayError::InvalidPayload)
        }
    }

    pub fn from_binance_json(
        payload: &[u8],
        price_scale: u32,
        quantity_scale: u32,
    ) -> Result<Self, ReplayError> {
        let event =
            crate::market::binance::parse_market_message(payload, price_scale, quantity_scale)
                .map_err(ReplayError::InvalidMarketMessage)?;
        Ok(Self::from_binance(event))
    }
}

pub struct EventReplay {
    events: Vec<HistoricalMarketEvent>,
    cursor: usize,
}

pub struct ReplayBuilder {
    events: Vec<HistoricalMarketEvent>,
    last_timestamp_ms: Option<i64>,
}

impl ReplayBuilder {
    pub fn new() -> Self {
        Self {
            events: Vec::new(),
            last_timestamp_ms: None,
        }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            events: Vec::with_capacity(capacity),
            last_timestamp_ms: None,
        }
    }

    pub fn push(&mut self, event: HistoricalMarketEvent) -> Result<(), ReplayError> {
        event.validate()?;
        let current_ms = event.timestamp_ms();
        if current_ms < 0 {
            return Err(ReplayError::InvalidTimestamp { current_ms });
        }
        if let Some(previous_ms) = self.last_timestamp_ms {
            if current_ms < previous_ms {
                return Err(ReplayError::OutOfOrder {
                    previous_ms,
                    current_ms,
                });
            }
        }
        self.last_timestamp_ms = Some(current_ms);
        self.events.push(event);
        Ok(())
    }

    pub fn push_binance_json(
        &mut self,
        payload: &[u8],
        price_scale: u32,
        quantity_scale: u32,
    ) -> Result<(), ReplayError> {
        self.push(HistoricalMarketEvent::from_binance_json(
            payload,
            price_scale,
            quantity_scale,
        )?)
    }

    pub fn finish(self) -> Result<EventReplay, ReplayError> {
        Ok(EventReplay::from_ordered_events(self.events))
    }
}

impl Default for ReplayBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl EventReplay {
    pub fn new(events: Vec<HistoricalMarketEvent>) -> Result<Self, ReplayError> {
        let mut previous_ms = None;
        for event in &events {
            event.validate()?;
            let current_ms = event.timestamp_ms();
            if current_ms < 0 {
                return Err(ReplayError::InvalidTimestamp { current_ms });
            }
            if let Some(previous_ms_value) = previous_ms {
                if current_ms < previous_ms_value {
                    return Err(ReplayError::OutOfOrder {
                        previous_ms: previous_ms_value,
                        current_ms,
                    });
                }
            }
            previous_ms = Some(current_ms);
        }
        Ok(Self::from_ordered_events(events))
    }

    fn from_ordered_events(events: Vec<HistoricalMarketEvent>) -> Self {
        Self { events, cursor: 0 }
    }

    pub fn remaining(&self) -> usize {
        self.events.len().saturating_sub(self.cursor)
    }

    pub fn run<S: ReplaySink>(&mut self, sink: &mut S) {
        while self.cursor < self.events.len() {
            sink.on_event(&self.events[self.cursor]);
            self.cursor += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Counter(usize);
    impl ReplaySink for Counter {
        fn on_event(&mut self, _event: &HistoricalMarketEvent) {
            self.0 += 1;
        }
    }

    fn mark(time: i64) -> HistoricalMarketEvent {
        HistoricalMarketEvent::MarkPrice {
            event_time_ms: time,
            symbol: "BTCUSDT".to_string(),
            mark_price_ticks: 100,
            index_price_ticks: 100,
            next_funding_time_ms: 0,
            latest_funding_rate_e8: None,
        }
    }

    #[test]
    fn converts_parsed_binance_events() {
        let raw = br#"{"e":"markPriceUpdate","E":1000,"s":"ABCUSDT","p":"12.3456","i":"12.3000","T":2000,"r":"-0.00010000"}"#;
        let parsed = crate::market::binance::parse_market_message(raw, 4, 2).unwrap();
        let event = HistoricalMarketEvent::from_binance(parsed);

        assert!(matches!(
            event,
            HistoricalMarketEvent::MarkPrice {
                event_time_ms: 1000,
                next_funding_time_ms: 2000,
                latest_funding_rate_e8: Some(-10_000),
                ..
            }
        ));
    }

    #[test]
    fn decodes_a_recorded_binance_line() {
        let raw = br#"{"stream":"abcusdt@markPrice@1s","data":{"e":"markPriceUpdate","E":1000,"s":"ABCUSDT","p":"12.3456","i":"12.3000","T":2000}}"#;
        let event = HistoricalMarketEvent::from_binance_json(raw, 4, 2).unwrap();
        assert!(matches!(
            event,
            HistoricalMarketEvent::MarkPrice {
                event_time_ms: 1000,
                ..
            }
        ));
    }

    #[test]
    fn rejects_out_of_order_events() {
        assert!(matches!(
            EventReplay::new(vec![mark(2), mark(1)]),
            Err(ReplayError::OutOfOrder { .. })
        ));
    }

    #[test]
    fn rejects_negative_event_timestamps() {
        assert_eq!(
            EventReplay::new(vec![mark(-1)]).err(),
            Some(ReplayError::InvalidTimestamp { current_ms: -1 })
        );

        let mut builder = ReplayBuilder::new();
        assert_eq!(
            builder.push(mark(-1)),
            Err(ReplayError::InvalidTimestamp { current_ms: -1 })
        );
        assert_eq!(builder.finish().unwrap().remaining(), 0);
    }

    #[test]
    fn builder_rejects_late_timestamp_before_finish() {
        let mut builder = ReplayBuilder::new();
        builder.push(mark(10)).unwrap();
        assert!(matches!(
            builder.push(mark(9)),
            Err(ReplayError::OutOfOrder { .. })
        ));
    }

    #[test]
    fn replays_each_event_once() {
        let mut replay = EventReplay::new(vec![mark(1), mark(2)]).unwrap();
        let mut counter = Counter(0);
        replay.run(&mut counter);
        assert_eq!(counter.0, 2);
        assert_eq!(replay.remaining(), 0);
    }

    #[test]
    fn rejects_invalid_replay_payloads() {
        let invalid = HistoricalMarketEvent::BookTicker {
            event_time_ms: 1,
            symbol: "BTCUSDT".into(),
            bid_price_ticks: 101,
            bid_quantity: 1,
            ask_price_ticks: 100,
            ask_quantity: 1,
        };
        assert_eq!(
            EventReplay::new(vec![invalid]).err(),
            Some(ReplayError::InvalidPayload)
        );
    }
}
