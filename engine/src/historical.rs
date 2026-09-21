//! Binance Public Data adapters used by historical replay and backtest tooling.
//! The official archive is ZIP-wrapped CSV; this module consumes the extracted
//! CSV stream so ingestion stays independent from a particular archive library.

use std::io::{self, BufRead};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicDataKind {
    Klines,
    Trades,
    AggTrades,
}

impl PublicDataKind {
    pub const fn directory(self) -> &'static str {
        match self {
            Self::Klines => "klines",
            Self::Trades => "trades",
            Self::AggTrades => "aggTrades",
        }
    }
}

pub fn monthly_download_url(
    kind: PublicDataKind,
    symbol: &str,
    interval: Option<&str>,
    year: u32,
    month: u32,
) -> Result<String, DataError> {
    let symbol = symbol.trim().to_ascii_uppercase();
    if symbol.is_empty() || !symbol.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(DataError::InvalidSymbol);
    }
    if !(1..=12).contains(&month) || year < 2017 {
        return Err(DataError::InvalidDate);
    }
    let (path, file) = match kind {
        PublicDataKind::Klines => {
            let interval = interval.ok_or(DataError::MissingInterval)?;
            if interval.is_empty() || !interval.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
                return Err(DataError::InvalidInterval);
            }
            let file = format!("{symbol}-{interval}-{year}-{month:02}.zip");
            (format!("klines/{symbol}/{interval}"), file)
        }
        PublicDataKind::Trades | PublicDataKind::AggTrades => {
            let file = format!("{symbol}-{}-{year}-{month:02}.zip", kind.directory());
            (format!("{}/{symbol}", kind.directory()), file)
        }
    };
    Ok(format!(
        "https://data.binance.vision/data/futures/um/monthly/{path}/{file}"
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KlineRow {
    pub open_time_ms: i64,
    pub open: String,
    pub high: String,
    pub low: String,
    pub close: String,
    pub volume: String,
    pub close_time_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeRow {
    pub trade_id: i64,
    pub price: String,
    pub quantity: String,
    pub quote_quantity: String,
    pub time_ms: i64,
    pub buyer_maker: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AggTradeRow {
    pub aggregate_trade_id: i64,
    pub price: String,
    pub quantity: String,
    pub first_trade_id: i64,
    pub last_trade_id: i64,
    pub time_ms: i64,
    pub buyer_maker: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HistoricalFileSummary {
    pub row_count: u64,
    pub first_timestamp_ms: Option<i64>,
    pub last_timestamp_ms: Option<i64>,
}

impl HistoricalFileSummary {
    fn require_non_empty(self) -> Result<Self, DataError> {
        if self.row_count == 0 {
            return Err(DataError::EmptyDataset);
        }
        Ok(self)
    }

    fn record(&mut self, timestamp_ms: i64, allow_equal: bool) -> Result<(), DataError> {
        if let Some(previous_ms) = self.last_timestamp_ms {
            let is_out_of_order =
                timestamp_ms < previous_ms || (!allow_equal && timestamp_ms == previous_ms);
            if is_out_of_order {
                return Err(DataError::NonMonotonicTimestamp {
                    previous_ms,
                    current_ms: timestamp_ms,
                });
            }
        }
        self.row_count = self
            .row_count
            .checked_add(1)
            .ok_or(DataError::RowCountOverflow)?;
        self.first_timestamp_ms.get_or_insert(timestamp_ms);
        self.last_timestamp_ms = Some(timestamp_ms);
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataError {
    InvalidSymbol,
    InvalidDate,
    MissingInterval,
    InvalidInterval,
    EmptyDataset,
    RowCountOverflow,
    Io,
    InvalidRow {
        expected_at_least: usize,
        actual: usize,
    },
    InvalidInteger,
    InvalidDecimal,
    InvalidBoolean,
    InvalidMarketData,
    NonMonotonicTimestamp {
        previous_ms: i64,
        current_ms: i64,
    },
    NonMonotonicIdentifier {
        previous: i64,
        current: i64,
    },
    OverlappingAggregateTradeRange {
        previous_last: i64,
        current_first: i64,
    },
}

impl From<io::Error> for DataError {
    fn from(_: io::Error) -> Self {
        Self::Io
    }
}

fn fields(line: &str) -> Vec<&str> {
    line.trim_end_matches(['\r', '\n']).split(',').collect()
}

fn is_header(fields: &[&str], first: &str) -> bool {
    fields.first().copied() == Some(first)
}

fn integer(value: &str) -> Result<i64, DataError> {
    value.trim().parse().map_err(|_| DataError::InvalidInteger)
}

fn finite_decimal(value: &str) -> Result<f64, DataError> {
    let parsed = value
        .trim()
        .parse::<f64>()
        .map_err(|_| DataError::InvalidDecimal)?;
    if !parsed.is_finite() {
        return Err(DataError::InvalidDecimal);
    }
    Ok(parsed)
}

fn boolean(value: &str) -> Result<bool, DataError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err(DataError::InvalidBoolean),
    }
}
pub fn parse_kline_row(line: &str) -> Result<Option<KlineRow>, DataError> {
    let values = fields(line);
    if is_header(&values, "open_time") {
        return Ok(None);
    }
    if values.len() < 7 {
        return Err(DataError::InvalidRow {
            expected_at_least: 7,
            actual: values.len(),
        });
    }
    let open_time_ms = integer(values[0])?;
    let open = finite_decimal(values[1])?;
    let high = finite_decimal(values[2])?;
    let low = finite_decimal(values[3])?;
    let close = finite_decimal(values[4])?;
    let volume = finite_decimal(values[5])?;
    let close_time_ms = integer(values[6])?;
    if open_time_ms < 0
        || close_time_ms < open_time_ms
        || open <= 0.0
        || high <= 0.0
        || low <= 0.0
        || close <= 0.0
        || volume < 0.0
        || low > open
        || low > close
        || high < open
        || high < close
    {
        return Err(DataError::InvalidMarketData);
    }
    Ok(Some(KlineRow {
        open_time_ms,
        open: values[1].to_owned(),
        high: values[2].to_owned(),
        low: values[3].to_owned(),
        close: values[4].to_owned(),
        volume: values[5].to_owned(),
        close_time_ms,
    }))
}

pub fn parse_trade_row(line: &str) -> Result<Option<TradeRow>, DataError> {
    let values = fields(line);
    if is_header(&values, "id") || is_header(&values, "trade_id") {
        return Ok(None);
    }
    if values.len() < 6 {
        return Err(DataError::InvalidRow {
            expected_at_least: 6,
            actual: values.len(),
        });
    }
    let trade_id = integer(values[0])?;
    let price = finite_decimal(values[1])?;
    let quantity = finite_decimal(values[2])?;
    let quote_quantity = finite_decimal(values[3])?;
    let time_ms = integer(values[4])?;
    if trade_id < 0 || price <= 0.0 || quantity <= 0.0 || quote_quantity <= 0.0 || time_ms < 0 {
        return Err(DataError::InvalidMarketData);
    }
    Ok(Some(TradeRow {
        trade_id,
        price: values[1].to_owned(),
        quantity: values[2].to_owned(),
        quote_quantity: values[3].to_owned(),
        time_ms,
        buyer_maker: boolean(values[5])?,
    }))
}

pub fn parse_agg_trade_row(line: &str) -> Result<Option<AggTradeRow>, DataError> {
    let values = fields(line);
    if is_header(&values, "agg_trade_id") || is_header(&values, "aggregate_trade_id") {
        return Ok(None);
    }
    if values.len() < 7 {
        return Err(DataError::InvalidRow {
            expected_at_least: 7,
            actual: values.len(),
        });
    }
    let aggregate_trade_id = integer(values[0])?;
    let price = finite_decimal(values[1])?;
    let quantity = finite_decimal(values[2])?;
    let first_trade_id = integer(values[3])?;
    let last_trade_id = integer(values[4])?;
    let time_ms = integer(values[5])?;
    if aggregate_trade_id < 0
        || price <= 0.0
        || quantity <= 0.0
        || first_trade_id < 0
        || last_trade_id < first_trade_id
        || time_ms < 0
    {
        return Err(DataError::InvalidMarketData);
    }
    Ok(Some(AggTradeRow {
        aggregate_trade_id,
        price: values[1].to_owned(),
        quantity: values[2].to_owned(),
        first_trade_id,
        last_trade_id,
        time_ms,
        buyer_maker: boolean(values[6])?,
    }))
}

pub fn summarize_klines<R: BufRead>(reader: R) -> Result<HistoricalFileSummary, DataError> {
    let mut summary = HistoricalFileSummary::default();
    for line in reader.lines() {
        if let Some(row) = parse_kline_row(&line?)? {
            summary.record(row.open_time_ms, false)?;
        }
    }
    summary.require_non_empty()
}

pub fn summarize_trades<R: BufRead>(reader: R) -> Result<HistoricalFileSummary, DataError> {
    let mut summary = HistoricalFileSummary::default();
    let mut previous_trade_id = None;
    for line in reader.lines() {
        if let Some(row) = parse_trade_row(&line?)? {
            if let Some(previous) = previous_trade_id {
                if row.trade_id <= previous {
                    return Err(DataError::NonMonotonicIdentifier {
                        previous,
                        current: row.trade_id,
                    });
                }
            }
            summary.record(row.time_ms, true)?;
            previous_trade_id = Some(row.trade_id);
        }
    }
    summary.require_non_empty()
}

pub fn summarize_agg_trades<R: BufRead>(reader: R) -> Result<HistoricalFileSummary, DataError> {
    let mut summary = HistoricalFileSummary::default();
    let mut previous_aggregate_trade_id = None;
    let mut previous_last_trade_id = None;
    for line in reader.lines() {
        if let Some(row) = parse_agg_trade_row(&line?)? {
            if let Some(previous) = previous_aggregate_trade_id {
                if row.aggregate_trade_id <= previous {
                    return Err(DataError::NonMonotonicIdentifier {
                        previous,
                        current: row.aggregate_trade_id,
                    });
                }
            }
            if let Some(previous_last) = previous_last_trade_id {
                if row.first_trade_id <= previous_last {
                    return Err(DataError::OverlappingAggregateTradeRange {
                        previous_last,
                        current_first: row.first_trade_id,
                    });
                }
            }
            summary.record(row.time_ms, true)?;
            previous_aggregate_trade_id = Some(row.aggregate_trade_id);
            previous_last_trade_id = Some(row.last_trade_id);
        }
    }
    summary.require_non_empty()
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn builds_official_um_monthly_kline_url() {
        assert_eq!(
            monthly_download_url(PublicDataKind::Klines, "cxmtusdt", Some("1m"), 2026, 9)
                .unwrap(),
            "https://data.binance.vision/data/futures/um/monthly/klines/CXMTUSDT/1m/CXMTUSDT-1m-2026-09.zip"
        );
    }

    #[test]
    fn empty_or_header_only_history_is_rejected() {
        assert_eq!(
            summarize_klines(Cursor::new("")),
            Err(DataError::EmptyDataset)
        );
        assert_eq!(
            summarize_klines(Cursor::new(
                "open_time,open,high,low,close,volume,close_time\n"
            )),
            Err(DataError::EmptyDataset)
        );
        assert_eq!(
            summarize_trades(Cursor::new("id,price,qty,quote_qty,time,is_buyer_maker\n")),
            Err(DataError::EmptyDataset)
        );
        assert_eq!(
            summarize_agg_trades(Cursor::new(
                "agg_trade_id,price,qty,first_id,last_id,time,is_buyer_maker\n"
            )),
            Err(DataError::EmptyDataset)
        );
    }

    #[test]
    fn parses_and_summarizes_kline_csv() {
        let csv = "open_time,open,high,low,close,volume,close_time\n1000,1,2,0.5,1.5,10,1999\n2000,1.5,3,1,2,20,2999\n";
        let summary = summarize_klines(Cursor::new(csv)).unwrap();
        assert_eq!(summary.row_count, 2);
        assert_eq!(summary.first_timestamp_ms, Some(1000));
        assert_eq!(summary.last_timestamp_ms, Some(2000));
    }

    #[test]
    fn rejects_duplicate_or_reversing_kline_open_times() {
        let duplicate = "1000,1,2,0.5,1.5,10,1999\n1000,1.5,3,1,2,20,1999\n";
        assert_eq!(
            summarize_klines(Cursor::new(duplicate)),
            Err(DataError::NonMonotonicTimestamp {
                previous_ms: 1000,
                current_ms: 1000,
            })
        );

        let reversing = "2000,1,2,0.5,1.5,10,2999\n1000,1.5,3,1,2,20,1999\n";
        assert_eq!(
            summarize_klines(Cursor::new(reversing)),
            Err(DataError::NonMonotonicTimestamp {
                previous_ms: 2000,
                current_ms: 1000,
            })
        );
    }

    #[test]
    fn trade_summaries_allow_same_millisecond_but_reject_time_reversal() {
        let same_millisecond = "1,12.3,4,49.2,1000,true\n2,12.4,5,62,1000,false\n";
        assert_eq!(
            summarize_trades(Cursor::new(same_millisecond))
                .unwrap()
                .row_count,
            2
        );

        let reversing = "1,12.3,4,49.2,2000,true\n2,12.4,5,62,1000,false\n";
        assert_eq!(
            summarize_trades(Cursor::new(reversing)),
            Err(DataError::NonMonotonicTimestamp {
                previous_ms: 2000,
                current_ms: 1000,
            })
        );

        let reversing_agg = "1,12.3,4,1,1,2000,true\n2,12.4,5,2,2,1000,false\n";
        assert_eq!(
            summarize_agg_trades(Cursor::new(reversing_agg)),
            Err(DataError::NonMonotonicTimestamp {
                previous_ms: 2000,
                current_ms: 1000,
            })
        );
    }

    #[test]
    fn trade_summaries_reject_duplicate_or_reversing_identifiers() {
        let duplicate = "1,12.3,4,49.2,1000,true\n1,12.4,5,62,1000,false\n";
        assert_eq!(
            summarize_trades(Cursor::new(duplicate)),
            Err(DataError::NonMonotonicIdentifier {
                previous: 1,
                current: 1,
            })
        );

        let reversing = "2,12.3,4,49.2,1000,true\n1,12.4,5,62,1001,false\n";
        assert_eq!(
            summarize_trades(Cursor::new(reversing)),
            Err(DataError::NonMonotonicIdentifier {
                previous: 2,
                current: 1,
            })
        );
    }

    #[test]
    fn aggregate_trade_summaries_reject_duplicate_ids_and_overlapping_ranges() {
        let duplicate_id = "1,12.3,4,1,2,1000,true\n1,12.4,5,3,4,1000,false\n";
        assert_eq!(
            summarize_agg_trades(Cursor::new(duplicate_id)),
            Err(DataError::NonMonotonicIdentifier {
                previous: 1,
                current: 1,
            })
        );

        let overlapping_range = "1,12.3,4,1,3,1000,true\n2,12.4,5,3,4,1000,false\n";
        assert_eq!(
            summarize_agg_trades(Cursor::new(overlapping_range)),
            Err(DataError::OverlappingAggregateTradeRange {
                previous_last: 3,
                current_first: 3,
            })
        );
    }

    #[test]
    fn parses_trade_and_agg_trade_rows() {
        let trade = parse_trade_row("7,12.3,4,49.2,1000,true").unwrap().unwrap();
        assert_eq!(trade.trade_id, 7);
        assert!(trade.buyer_maker);
        let agg = parse_agg_trade_row("8,12.3,4,7,7,1000,false")
            .unwrap()
            .unwrap();
        assert_eq!(agg.aggregate_trade_id, 8);
        assert!(!agg.buyer_maker);
    }

    #[test]
    fn rejects_non_finite_or_impossible_market_rows() {
        assert_eq!(
            parse_kline_row("1000,NaN,2,0.5,1.5,10,1999"),
            Err(DataError::InvalidDecimal)
        );
        assert_eq!(
            parse_kline_row("1000,1,2,0.5,3,10,1999"),
            Err(DataError::InvalidMarketData)
        );
        assert_eq!(
            parse_kline_row("1000,1,2,0.5,1.5,-1,1999"),
            Err(DataError::InvalidMarketData)
        );
        assert_eq!(
            parse_kline_row("1000,1,2,0.5,1.5,10,999"),
            Err(DataError::InvalidMarketData)
        );
        assert_eq!(
            parse_trade_row("1,12.3,0,0,1000,true"),
            Err(DataError::InvalidMarketData)
        );
        assert_eq!(
            parse_trade_row("1,12.3,4,49.2,-1,true"),
            Err(DataError::InvalidMarketData)
        );
        assert_eq!(
            parse_agg_trade_row("8,12.3,4,9,7,1000,false"),
            Err(DataError::InvalidMarketData)
        );
    }

    #[test]
    fn rejects_malformed_rows_without_partial_acceptance() {
        assert!(matches!(
            parse_kline_row("1,2,3"),
            Err(DataError::InvalidRow { .. })
        ));
        assert_eq!(
            parse_trade_row("1,2,3,4,5,maybe"),
            Err(DataError::InvalidBoolean)
        );
    }

    #[test]
    fn rejects_invalid_download_parameters() {
        assert_eq!(
            monthly_download_url(PublicDataKind::Klines, "CX-MT", Some("1m"), 2026, 1),
            Err(DataError::InvalidSymbol)
        );
        assert_eq!(
            monthly_download_url(PublicDataKind::Klines, "CXMTUSDT", None, 2026, 1),
            Err(DataError::MissingInterval)
        );
        for unsafe_interval in ["../1m", "1m?raw=1", "1m#fragment", r"1m\archive", "1 m"] {
            assert_eq!(
                monthly_download_url(
                    PublicDataKind::Klines,
                    "CXMTUSDT",
                    Some(unsafe_interval),
                    2026,
                    1
                ),
                Err(DataError::InvalidInterval),
                "{unsafe_interval} must not enter the archive URL"
            );
        }
        assert!(
            monthly_download_url(PublicDataKind::Klines, "CXMTUSDT", Some("1M"), 2026, 1)
                .unwrap()
                .contains("/1M/")
        );
    }

    #[test]
    fn summary_rejects_row_count_exhaustion() {
        let mut summary = HistoricalFileSummary {
            row_count: u64::MAX,
            first_timestamp_ms: Some(1),
            last_timestamp_ms: Some(1),
        };
        assert_eq!(summary.record(2, false), Err(DataError::RowCountOverflow));
        assert_eq!(summary.row_count, u64::MAX);
        assert_eq!(summary.last_timestamp_ms, Some(1));
    }
}
