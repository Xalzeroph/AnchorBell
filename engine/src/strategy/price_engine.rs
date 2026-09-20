const PICO_BPS_SCALE: i128 = 1_000_000_000_000;

#[derive(Debug, Clone, Copy)]
pub struct MakerPriceEngine {
    pub offset_bps: i64,
    pub offset_pico_bps: i64,
}

impl MakerPriceEngine {
    pub fn new(offset_bps: i64) -> Self {
        Self {
            offset_bps,
            offset_pico_bps: 0,
        }
    }

    pub fn new_precise(offset_pico_bps: i64) -> Self {
        Self {
            offset_bps: ((i128::from(offset_pico_bps) + PICO_BPS_SCALE / 2) / PICO_BPS_SCALE)
                .clamp(0, i128::from(i64::MAX)) as i64,
            offset_pico_bps,
        }
    }

    #[inline]
    pub fn buy_price(&self, index_price: i64) -> i64 {
        let offset = if self.offset_pico_bps != 0 {
            i128::from(self.offset_pico_bps)
        } else {
            i128::from(self.offset_bps) * PICO_BPS_SCALE
        };
        if offset < 0 {
            return 0;
        }
        scaled_price_precise(index_price, -offset).unwrap_or(0)
    }

    #[inline]
    pub fn sell_price(&self, index_price: i64) -> i64 {
        let offset = if self.offset_pico_bps != 0 {
            i128::from(self.offset_pico_bps)
        } else {
            i128::from(self.offset_bps) * PICO_BPS_SCALE
        };
        if offset < 0 {
            return 0;
        }
        scaled_price_precise(index_price, offset).unwrap_or(0)
    }
}

#[inline]
fn scaled_price_precise(index_price: i64, offset_pico_bps: i128) -> Option<i64> {
    if index_price <= 0 {
        return None;
    }
    let adjustment = i128::from(index_price)
        .checked_mul(offset_pico_bps)?
        .checked_div(10_000 * PICO_BPS_SCALE)?;
    let price = i128::from(index_price).checked_add(adjustment)?;
    let price = i64::try_from(price).ok()?;
    (price > 0).then_some(price)
}

#[cfg(test)]
mod tests {
    use super::MakerPriceEngine;

    #[test]
    fn applies_offset_in_bps() {
        let engine = MakerPriceEngine::new(100);
        assert_eq!(engine.buy_price(100_000), 99_000);
        assert_eq!(engine.sell_price(100_000), 101_000);
    }

    #[test]
    fn unrepresentable_prices_fail_closed() {
        let engine = MakerPriceEngine::new(i64::MAX);
        assert_eq!(engine.buy_price(i64::MAX), 0);
        assert_eq!(engine.sell_price(i64::MAX), 0);
        assert_eq!(MakerPriceEngine::new(-1).buy_price(100_000), 0);
        assert_eq!(MakerPriceEngine::new(1).sell_price(0), 0);
    }
}
