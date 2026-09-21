#[derive(Debug, Clone, Copy)]
pub struct ExchangeOrder {
    pub client_id: u64,
    pub price: i64,
    pub quantity: i64,
    pub post_only: bool,
    pub reduce_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayResult {
    /// The exchange acknowledged the operation.
    Accepted,
    /// The request was rejected by a local policy boundary.
    Rejected,
    /// No live transport is bound to this gateway.
    Unavailable,
}

pub trait ExecutionGateway {
    fn submit(&self, order: ExchangeOrder) -> GatewayResult;
    fn cancel(&self, client_id: u64) -> GatewayResult;
}

pub struct SimulationGateway;

impl ExecutionGateway for SimulationGateway {
    fn submit(&self, order: ExchangeOrder) -> GatewayResult {
        if order.client_id == 0 || order.price <= 0 || order.quantity <= 0 {
            return GatewayResult::Rejected;
        }
        if order.post_only || order.reduce_only {
            GatewayResult::Accepted
        } else {
            GatewayResult::Rejected
        }
    }

    fn cancel(&self, client_id: u64) -> GatewayResult {
        if client_id == 0 {
            GatewayResult::Rejected
        } else {
            GatewayResult::Accepted
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulation_gateway_rejects_malformed_orders_and_cancels() {
        let gateway = SimulationGateway;
        for order in [
            ExchangeOrder {
                client_id: 0,
                price: 100,
                quantity: 1,
                post_only: true,
                reduce_only: false,
            },
            ExchangeOrder {
                client_id: 1,
                price: 0,
                quantity: 1,
                post_only: true,
                reduce_only: false,
            },
            ExchangeOrder {
                client_id: 1,
                price: 100,
                quantity: 0,
                post_only: true,
                reduce_only: false,
            },
        ] {
            assert_eq!(gateway.submit(order), GatewayResult::Rejected);
        }
        assert_eq!(gateway.cancel(0), GatewayResult::Rejected);
    }
}
