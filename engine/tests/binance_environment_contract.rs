use std::str::FromStr;

use anchorbell_engine::execution::{BinanceEnvironment, EnvironmentParseError};

#[test]
fn environment_aliases_and_unknown_values_are_explicit() {
    assert_eq!(
        BinanceEnvironment::from_str("demo"),
        Ok(BinanceEnvironment::Testnet)
    );
    assert_eq!(
        BinanceEnvironment::from_str("mainnet"),
        Ok(BinanceEnvironment::Production)
    );
    assert_eq!(
        BinanceEnvironment::from_str("not-an-environment"),
        Err(EnvironmentParseError::Unsupported)
    );
}

#[test]
fn testnet_and_production_have_distinct_runtime_endpoints() {
    let testnet = BinanceEnvironment::Testnet.endpoints();
    let production = BinanceEnvironment::Production.endpoints();

    assert_ne!(testnet.rest_base, production.rest_base);
    assert_ne!(testnet.market_ws_base, production.market_ws_base);
    assert!(!testnet.order_ws_base.is_empty());
    assert!(!production.order_ws_base.is_empty());
}
