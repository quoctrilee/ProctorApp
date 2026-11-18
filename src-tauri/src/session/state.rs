use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Session state machine states
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub enum SessionState {
    Idle,
    Joined,
    Ready,
    InProgress,
    Finishing,
    Finished,
}

impl SessionState {
    pub fn as_db_str(&self) -> &'static str {
        match self {
            SessionState::Idle => "IDLE",
            SessionState::Joined => "JOINED",
            SessionState::Ready => "READY",
            SessionState::InProgress => "IN_PROGRESS",
            SessionState::Finishing => "FINISHING",
            SessionState::Finished => "FINISHED",
        }
    }

    pub fn from_db_str(s: &str) -> Option<Self> {
        match s {
            "IDLE" => Some(SessionState::Idle),
            "JOINED" => Some(SessionState::Joined),
            "READY" => Some(SessionState::Ready),
            "IN_PROGRESS" => Some(SessionState::InProgress),
            "FINISHING" => Some(SessionState::Finishing),
            "FINISHED" => Some(SessionState::Finished),
            _ => None,
        }
    }

    /// Check if a state transition is valid
    pub fn can_transition_to(&self, target: SessionState) -> bool {
        matches!(
            (self, target),
            (SessionState::Idle, SessionState::Joined)
                | (SessionState::Joined, SessionState::Ready)
                | (SessionState::Joined, SessionState::Idle) // cancel
                | (SessionState::Ready, SessionState::InProgress)
                | (SessionState::Ready, SessionState::Idle) // cancel
                | (SessionState::Ready, SessionState::Joined) // re-preflight
                | (SessionState::InProgress, SessionState::Finishing)
                | (SessionState::Finishing, SessionState::Finished)
        )
    }
}

impl std::fmt::Display for SessionState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_db_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_transitions() {
        assert!(SessionState::Idle.can_transition_to(SessionState::Joined));
        assert!(SessionState::Joined.can_transition_to(SessionState::Ready));
        assert!(SessionState::Ready.can_transition_to(SessionState::InProgress));
        assert!(SessionState::InProgress.can_transition_to(SessionState::Finishing));
        assert!(SessionState::Finishing.can_transition_to(SessionState::Finished));
    }

    #[test]
    fn test_invalid_transitions() {
        assert!(!SessionState::Idle.can_transition_to(SessionState::InProgress));
        assert!(!SessionState::Joined.can_transition_to(SessionState::Finishing));
        assert!(!SessionState::Finished.can_transition_to(SessionState::Idle));
        assert!(!SessionState::InProgress.can_transition_to(SessionState::Joined));
    }

    #[test]
    fn test_db_roundtrip() {
        for state in [
            SessionState::Idle,
            SessionState::Joined,
            SessionState::Ready,
            SessionState::InProgress,
            SessionState::Finishing,
            SessionState::Finished,
        ] {
            assert_eq!(SessionState::from_db_str(state.as_db_str()), Some(state));
        }
    }
}
