use crate::{
    execution::BinanceEnvironment,
    simulation::engine::{BinanceIndexAnchorSet, SimulationError},
};

fn validate_request(
    symbols: &[String],
    price_scale: u32,
    anchor_kline_interval: &str,
    anchor_kline_lookback_ms: u64,
    anchor_kline_limit: usize,
) -> Result<(), SimulationError> {
    let mut unique = std::collections::BTreeSet::new();
    if symbols.is_empty()
        || symbols.iter().any(|symbol| {
            symbol.trim().is_empty()
                || symbol.trim() != symbol
                || symbol.to_ascii_uppercase() != *symbol
                || !unique.insert(symbol)
        })
        || price_scale > 18
        || anchor_kline_interval.trim().is_empty()
        || anchor_kline_interval.trim() != anchor_kline_interval
        || anchor_kline_lookback_ms == 0
        || anchor_kline_limit == 0
    {
        return Err(SimulationError::InvalidConfig(
            "invalid reference authority request",
        ));
    }
    Ok(())
}

/// Single authority for fetching and validating runtime anchor/reference data.
///
/// Consumers must use this port instead of reaching into a simulation or
/// execution implementation. The returned set is immutable for the caller's
/// run and carries the FX provenance used for local-currency reporting.
pub async fn fetch(
    environment: BinanceEnvironment,
    symbols: &[String],
    price_scale: u32,
    anchor_kline_interval: &str,
    anchor_kline_lookback_ms: u64,
    anchor_kline_limit: usize,
    http_proxy: Option<&str>,
) -> Result<BinanceIndexAnchorSet, SimulationError> {
    validate_request(
        symbols,
        price_scale,
        anchor_kline_interval,
        anchor_kline_lookback_ms,
        anchor_kline_limit,
    )?;
    crate::simulation::engine::load_index_anchor_set_internal(
        environment,
        symbols,
        price_scale,
        anchor_kline_interval,
        anchor_kline_lookback_ms,
        anchor_kline_limit,
        http_proxy,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_noncanonical_reference_requests_before_network_access() {
        assert!(validate_request(&[], 8, "1m", 1, 1).is_err());
        assert!(validate_request(&[" btcusdt".into()], 8, "1m", 1, 1).is_err());
        assert!(validate_request(&["BTCUSDT".into(), "BTCUSDT".into()], 8, "1m", 1, 1).is_err());
        assert!(validate_request(&["BTCUSDT".into()], 19, "1m", 1, 1).is_err());
    }
}
