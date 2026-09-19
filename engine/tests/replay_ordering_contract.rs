use anchorbell_engine::replay::{
    EventReplay, HistoricalMarketEvent, ReplayError, ReplaySink,
};

struct Counter(usize);

impl ReplaySink for Counter {
    fn on_event(&mut self, _event: &HistoricalMarketEvent) {
        self.0 += 1;
    }
}

fn mark(time: i64) -> HistoricalMarketEvent {
    HistoricalMarketEvent::MarkPrice {
        event_time_ms: time,
        symbol: "BTCUSDT".to_owned(),
        mark_price_ticks: 100,
        index_price_ticks: 100,
        next_funding_time_ms: 0,
        latest_funding_rate_e8: None,
    }
}

#[test]
fn replay_rejects_out_of_order_events() {
    assert!(matches!(
        EventReplay::new(vec![mark(2), mark(1)]),
        Err(ReplayError::OutOfOrder { .. })
    ));
}

#[test]
fn replay_consumes_each_event_once() {
    let mut replay = EventReplay::new(vec![mark(1), mark(2)]).unwrap();
    let mut counter = Counter(0);

    replay.run(&mut counter);

    assert_eq!(counter.0, 2);
    assert_eq!(replay.remaining(), 0);
}
