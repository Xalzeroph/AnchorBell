use super::Side;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrderLimits {
    pub min_price_ticks: i64,
    pub max_price_ticks: i64,
    pub price_tick: i64,
    pub min_quantity: i64,
    pub max_quantity: i64,
    pub quantity_step: i64,
    pub min_notional_ticks: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitError {
    NonPositive,
    InvalidLimits,
    InvalidBook,
    PriceOutOfRange,
    PriceNotOnTick,
    QuantityOutOfRange,
    QuantityNotOnStep,
    NotionalTooSmall,
    WouldTakeLiquidity,
}

impl OrderLimits {
    pub fn validate(
        &self,
        side: Side,
        price_ticks: i64,
        quantity: i64,
        best_bid_ticks: i64,
        best_ask_ticks: i64,
    ) -> Result<(), LimitError> {
        if self.min_price_ticks <= 0
            || self.max_price_ticks < self.min_price_ticks
            || self.min_quantity <= 0
            || self.max_quantity < self.min_quantity
            || self.min_notional_ticks < 0
            || self.price_tick <= 0
            || self.quantity_step <= 0
            || self.min_price_ticks % self.price_tick != 0
            || self.max_price_ticks % self.price_tick != 0
            || self.min_quantity % self.quantity_step != 0
            || self.max_quantity % self.quantity_step != 0
        {
            return Err(LimitError::InvalidLimits);
        }
        if best_bid_ticks <= 0 || best_ask_ticks <= best_bid_ticks {
            return Err(LimitError::InvalidBook);
        }
        if price_ticks <= 0 || quantity <= 0 {
            return Err(LimitError::NonPositive);
        }
        if price_ticks < self.min_price_ticks || price_ticks > self.max_price_ticks {
            return Err(LimitError::PriceOutOfRange);
        }
        if price_ticks % self.price_tick != 0 {
            return Err(LimitError::PriceNotOnTick);
        }
        if quantity < self.min_quantity || quantity > self.max_quantity {
            return Err(LimitError::QuantityOutOfRange);
        }
        if quantity % self.quantity_step != 0 {
            return Err(LimitError::QuantityNotOnStep);
        }
        if i128::from(price_ticks) * i128::from(quantity) < i128::from(self.min_notional_ticks) {
            return Err(LimitError::NotionalTooSmall);
        }
        match side {
            Side::Buy if price_ticks >= best_ask_ticks => Err(LimitError::WouldTakeLiquidity),
            Side::Sell if price_ticks <= best_bid_ticks => Err(LimitError::WouldTakeLiquidity),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> OrderLimits {
        OrderLimits {
            min_price_ticks: 1,
            max_price_ticks: 1_000_000,
            price_tick: 5,
            min_quantity: 10,
            max_quantity: 1_000,
            quantity_step: 5,
            min_notional_ticks: 1_000,
        }
    }

    #[test]
    fn accepts_passive_order_on_exchange_filters() {
        assert_eq!(limits().validate(Side::Buy, 995, 10, 990, 1_000), Ok(()));
    }

    #[test]
    fn rejects_taker_price_before_transport() {
        assert_eq!(
            limits().validate(Side::Buy, 1_000, 10, 990, 1_000),
            Err(LimitError::WouldTakeLiquidity)
        );
        assert_eq!(
            limits().validate(Side::Sell, 990, 10, 990, 1_000),
            Err(LimitError::WouldTakeLiquidity)
        );
    }

    #[test]
    fn rejects_invalid_tick_lot_and_notional() {
        assert_eq!(
            limits().validate(Side::Buy, 997, 10, 990, 1_000),
            Err(LimitError::PriceNotOnTick)
        );
        assert_eq!(
            limits().validate(Side::Buy, 995, 11, 990, 1_000),
            Err(LimitError::QuantityNotOnStep)
        );
        assert_eq!(
            OrderLimits {
                min_notional_ticks: 10_000,
                ..limits()
            }
            .validate(Side::Buy, 995, 10, 990, 1_000),
            Err(LimitError::NotionalTooSmall)
        );
    }

    #[test]
    fn rejects_invalid_limits_and_market_books() {
        assert_eq!(
            OrderLimits {
                max_quantity: 5,
                ..limits()
            }
            .validate(Side::Buy, 995, 10, 990, 1_000),
            Err(LimitError::InvalidLimits)
        );
        assert_eq!(
            limits().validate(Side::Buy, 995, 10, 1_000, 1_000),
            Err(LimitError::InvalidBook)
        );
    }

    #[test]
    fn rejects_filter_bounds_that_are_off_grid() {
        for invalid in [
            OrderLimits {
                min_price_ticks: 2,
                ..limits()
            },
            OrderLimits {
                max_price_ticks: 999_999,
                ..limits()
            },
            OrderLimits {
                min_quantity: 11,
                ..limits()
            },
            OrderLimits {
                max_quantity: 999,
                ..limits()
            },
        ] {
            assert_eq!(
                invalid.validate(Side::Buy, 995, 10, 990, 1_000),
                Err(LimitError::InvalidLimits)
            );
        }
    }
}
