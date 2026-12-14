//! Account continuation/retry criteria are committed snapshots, never edited UI fields.
use std::time::{Duration, Instant};
use yasomi_engine::EngineError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Boards,
    Pins,
}
impl Operation {
    pub fn name(self) -> &'static str {
        match self {
            Self::Boards => "boards",
            Self::Pins => "pins",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub account: String,
    pub operation: Operation,
    pub board: String,
    pub bookmark: Option<String>,
}
pub struct Failure {
    pub message: String,
    pub reauthorize: bool,
    pub retryable: bool,
    pub delay_seconds: u64,
}
pub fn failure(error: &EngineError, authorizing: bool) -> Failure {
    let (message, reauthorize, retryable, delay_seconds) = match error {
        EngineError::Cancelled => ("Account request cancelled.".into(), false, false, 0),
        EngineError::Http(401 | 403) => ("Authorization expired or the required read permission is unavailable. Reconnect with approved Pinterest permissions.".into(), true, false, 0),
        EngineError::Invalid(_) if authorizing => ("Stored authorization is unavailable. Reconnect the selected account.".into(), true, false, 0),
        EngineError::RetryAfter { retry_after_secs, .. } => ("Pinterest requested a retry delay. The failed request is preserved and retry stays locked until the delay expires.".into(), false, true, *retry_after_secs),
        EngineError::Http(429) => ("Pinterest rate limit reached. Wait before retrying; the source supplied no retry duration.".into(), false, true, 0),
        EngineError::Http(status) => (format!("Pinterest returned HTTP {status}. Retry the failed request when the service is available."), false, true, 0),
        EngineError::Parse(_) | EngineError::Invalid(_) => ("Pinterest returned an invalid response or request. Check the board ID or retry; no raw response is displayed.".into(), false, true, 0),
        _ => ("Account request failed. Check the connection or retry the failed request.".into(), false, true, 0),
    };
    Failure {
        message,
        reauthorize,
        retryable,
        delay_seconds,
    }
}
#[derive(Default)]
pub struct Retry {
    request: Option<Request>,
    deadline: Option<Instant>,
    blocked: bool,
}
impl Retry {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn record(&mut self, request: Request, failure: &Failure, now: Instant) {
        self.clear();
        if failure.retryable {
            self.deadline = now.checked_add(Duration::from_secs(failure.delay_seconds));
            self.blocked = self.deadline.is_none() && failure.delay_seconds > 0;
            self.request = Some(request);
        }
    }
    pub fn remaining(&self, now: Instant) -> u64 {
        self.deadline
            .map(|deadline| {
                let duration = deadline.saturating_duration_since(now);
                duration.as_secs() + u64::from(duration.subsec_nanos() > 0)
            })
            .unwrap_or(0)
    }
    pub fn ready(&self, account: &str, now: Instant) -> Option<Request> {
        self.request
            .as_ref()
            .filter(|request| {
                request.account == account && !self.blocked && self.remaining(now) == 0
            })
            .cloned()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> Request {
        Request {
            account: "A".into(),
            operation: Operation::Pins,
            board: "123".into(),
            bookmark: Some("second-page".into()),
        }
    }
    #[test]
    fn retry_keeps_failed_cursor_and_scope_and_respects_monotonic_delay() {
        let now = Instant::now();
        let mut retry = Retry::default();
        let original = request();
        retry.record(
            original.clone(),
            &failure(
                &EngineError::RetryAfter {
                    status: 429,
                    retry_after_secs: 5,
                },
                false,
            ),
            now,
        );
        assert!(retry.ready("A", now + Duration::from_secs(4)).is_none());
        assert_eq!(
            retry.ready("A", now + Duration::from_secs(5)),
            Some(original)
        );
        assert!(retry.ready("B", now + Duration::from_secs(10)).is_none());
        retry.clear();
        assert!(retry.ready("A", now + Duration::from_secs(10)).is_none());
    }
    #[test]
    fn expired_and_missing_authorization_never_enable_blind_retry_or_echo_secrets() {
        let now = Instant::now();
        let mut retry = Retry::default();
        for error in [
            EngineError::Http(401),
            EngineError::Http(403),
            EngineError::Invalid("synthetic secret must not appear".into()),
        ] {
            let notice = failure(&error, true);
            assert!(notice.reauthorize);
            assert!(!notice.message.contains("synthetic secret"));
            retry.record(request(), &notice, now);
            assert!(retry.ready("A", now).is_none());
        }
        assert!(failure(&EngineError::Http(503), false).retryable);
    }
}
