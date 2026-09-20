use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Connected,
    Draining,
    Halted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionAction {
    Connect,
    SendPing,
    Reconnect,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconnectPolicy {
    pub initial_delay: Duration,
    pub max_delay: Duration,
    pub max_attempts: Option<u32>,
    /// A connection must stay up this long before failures reset backoff.
    pub stable_connection_reset_after: Duration,
}

impl Default for ReconnectPolicy {
    fn default() -> Self {
        Self {
            initial_delay: Duration::from_millis(250),
            max_delay: Duration::from_secs(10),
            max_attempts: None,
            stable_connection_reset_after: Duration::from_secs(30),
        }
    }
}

impl ReconnectPolicy {
    pub fn validate(&self) -> bool {
        !self.initial_delay.is_zero()
            && !self.max_delay.is_zero()
            && self.initial_delay <= self.max_delay
            && !self.stable_connection_reset_after.is_zero()
    }

    pub fn delay_for(&self, attempt: u32) -> Duration {
        let multiplier = 1u32.checked_shl(attempt.min(16)).unwrap_or(u32::MAX);
        let delay = self.initial_delay.saturating_mul(multiplier);
        delay.min(self.max_delay)
    }

    pub fn allows_attempt(&self, attempt: u32) -> bool {
        self.max_attempts.is_none_or(|limit| attempt < limit)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionSupervisor {
    state: ConnectionState,
    attempts: u32,
    connected_at: Option<Instant>,
    last_application_at: Option<Instant>,
    policy: ReconnectPolicy,
}

impl ConnectionSupervisor {
    pub fn new(policy: ReconnectPolicy) -> Self {
        let policy = if policy.validate() {
            policy
        } else {
            ReconnectPolicy::default()
        };
        Self {
            state: ConnectionState::Disconnected,
            attempts: 0,
            connected_at: None,
            last_application_at: None,
            policy,
        }
    }

    pub fn state(&self) -> ConnectionState {
        self.state
    }

    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    pub fn on_connecting(&mut self) -> ConnectionAction {
        self.state = ConnectionState::Connecting;
        ConnectionAction::Connect
    }

    pub fn on_connected(&mut self) {
        self.state = ConnectionState::Connected;
        let now = Instant::now();
        self.connected_at = Some(now);
        self.last_application_at = Some(now);
    }

    pub fn on_application(&mut self) {
        if self.state == ConnectionState::Connected {
            self.last_application_at = Some(Instant::now());
        }
    }

    pub fn on_control(&mut self) {
        // Control frames prove transport liveness, but not market-data liveness.
    }

    pub fn application_stale(&self, max_silence: Duration) -> bool {
        self.last_application_at
            .is_none_or(|received_at| received_at.elapsed() >= max_silence)
    }

    pub fn should_rotate(&self) -> bool {
        self.connected_at
            .is_some_and(|connected_at| connected_at.elapsed() >= Duration::from_secs(23 * 60 * 60))
    }

    pub fn on_disconnect(&mut self) -> Option<(ConnectionAction, Duration)> {
        if self.state == ConnectionState::Halted {
            return Some((ConnectionAction::Stop, Duration::ZERO));
        }
        self.state = ConnectionState::Disconnected;
        self.last_application_at = None;
        let was_stable = self.connected_at.take().is_some_and(|connected_at| {
            connected_at.elapsed() >= self.policy.stable_connection_reset_after
        });
        if was_stable {
            self.attempts = 0;
        }
        if !self.policy.allows_attempt(self.attempts) {
            self.state = ConnectionState::Halted;
            return Some((ConnectionAction::Stop, Duration::ZERO));
        }
        let delay = self.policy.delay_for(self.attempts);
        let Some(attempts) = self.attempts.checked_add(1) else {
            self.state = ConnectionState::Halted;
            return Some((ConnectionAction::Stop, Duration::ZERO));
        };
        self.attempts = attempts;
        Some((ConnectionAction::Reconnect, delay))
    }

    pub fn begin_draining(&mut self) {
        self.connected_at = None;
        self.last_application_at = None;
        self.state = ConnectionState::Draining;
    }

    pub fn halt(&mut self) {
        self.connected_at = None;
        self.last_application_at = None;
        self.state = ConnectionState::Halted;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponential_backoff_is_bounded() {
        let policy = ReconnectPolicy::default();
        assert_eq!(policy.delay_for(0), Duration::from_millis(250));
        assert_eq!(policy.delay_for(1), Duration::from_millis(500));
        assert_eq!(policy.delay_for(10), Duration::from_secs(10));
    }

    #[test]
    fn connection_attempts_reset_only_after_stable_connection() {
        let mut supervisor = ConnectionSupervisor::new(ReconnectPolicy::default());
        supervisor.on_connecting();
        supervisor.on_disconnect();
        assert_eq!(supervisor.attempts(), 1);
        supervisor.on_connected();
        assert_eq!(supervisor.attempts(), 1);
    }

    #[test]
    fn stable_connection_resets_backoff_after_a_transient_streak() {
        let policy = ReconnectPolicy {
            stable_connection_reset_after: Duration::ZERO,
            ..ReconnectPolicy::default()
        };
        let mut supervisor = ConnectionSupervisor::new(policy);
        supervisor.on_disconnect();
        supervisor.on_connecting();
        supervisor.on_connected();
        assert_eq!(
            supervisor.on_disconnect(),
            Some((ConnectionAction::Reconnect, Duration::from_millis(500)))
        );
    }

    #[test]
    fn finite_policy_halts_after_limit() {
        let policy = ReconnectPolicy {
            max_attempts: Some(1),
            ..ReconnectPolicy::default()
        };
        let mut supervisor = ConnectionSupervisor::new(policy);
        assert_eq!(
            supervisor.on_disconnect(),
            Some((ConnectionAction::Reconnect, Duration::from_millis(250)))
        );
        assert_eq!(
            supervisor.on_disconnect(),
            Some((ConnectionAction::Stop, Duration::ZERO))
        );
        assert_eq!(supervisor.state(), ConnectionState::Halted);
    }

    #[test]
    fn invalid_backoff_policy_is_replaced_with_safe_defaults() {
        let policy = ReconnectPolicy {
            initial_delay: Duration::ZERO,
            ..ReconnectPolicy::default()
        };
        let mut supervisor = ConnectionSupervisor::new(policy);
        assert_eq!(
            supervisor.on_disconnect(),
            Some((ConnectionAction::Reconnect, Duration::from_millis(250)))
        );
    }

    #[test]
    fn exhausted_attempt_counter_halts_instead_of_reusing_identity() {
        let mut supervisor = ConnectionSupervisor::new(ReconnectPolicy::default());
        supervisor.attempts = u32::MAX;
        assert_eq!(
            supervisor.on_disconnect(),
            Some((ConnectionAction::Stop, Duration::ZERO))
        );
        assert_eq!(supervisor.state(), ConnectionState::Halted);
        assert_eq!(supervisor.attempts(), u32::MAX);
    }
}
