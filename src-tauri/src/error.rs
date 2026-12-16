use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Invalid state: {0}")]
    InvalidState(String),

    #[error("Invalid code")]
    InvalidCode,

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Network error: {0}")]
    Network(String),

    #[error("Server error: {0}")]
    Server(String),

    #[error("Unauthorized")]
    Unauthorized,

    #[error("Preflight failed ({0}): {1}")]
    PreflightFailed(&'static str, String),

    #[error("Internal error: {0}")]
    Internal(String),

    #[error("Database error: {0}")]
    Database(String),

    #[error("Wrong exit code")]
    WrongCode,
}

#[derive(Debug, Serialize, Clone)]
pub struct ErrorResponse {
    pub code: String,
    pub message: String,
}

impl From<&AppError> for ErrorResponse {
    fn from(err: &AppError) -> Self {
        let (code, message) = match err {
            AppError::InvalidState(msg) => ("INVALID_STATE".to_string(), msg.clone()),
            AppError::InvalidCode => ("INVALID_CODE".to_string(), "Mã phiên không đúng".into()),
            AppError::NotFound(msg) => ("NOT_FOUND".to_string(), msg.clone()),
            AppError::Validation(msg) => ("VALIDATION".to_string(), msg.clone()),
            AppError::Network(msg) => ("NETWORK".to_string(), msg.clone()),
            AppError::Server(msg) => match msg.as_str() {
                "SESSION_EXPIRED" => ("SESSION_EXPIRED".to_string(), "Phiên thi đã hết hạn".to_string()),
                "SESSION_ENDED" => ("SESSION_ENDED".to_string(), "Phiên thi đã kết thúc".to_string()),
                "ACTIVE_ON_OTHER_DEVICE" => (
                    "ACTIVE_ON_OTHER_DEVICE".to_string(),
                    "Tài khoản đang hoạt động trên thiết bị khác".to_string(),
                ),
                "ALREADY_JOINED" => ("ACTIVE_ON_OTHER_DEVICE".to_string(), "Tài khoản đang hoạt động trên thiết bị khác".to_string()),
                _ => ("SERVER".to_string(), msg.clone()),
            },
            AppError::Unauthorized => ("UNAUTHORIZED".to_string(), "Phiên đã hết hiệu lực".into()),
            AppError::PreflightFailed(_, msg) => ("PREFLIGHT_FAILED".to_string(), msg.clone()),
            AppError::Internal(msg) => ("INTERNAL".to_string(), msg.clone()),
            AppError::Database(msg) => ("DATABASE".to_string(), msg.clone()),
            AppError::WrongCode => ("WRONG_CODE".to_string(), "Mã thoát khẩn cấp không đúng".into()),
        };
        ErrorResponse { code, message }
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        ErrorResponse::from(self).serialize(serializer)
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(err: rusqlite::Error) -> Self {
        AppError::Database(err.to_string())
    }
}

impl From<reqwest::Error> for AppError {
    fn from(err: reqwest::Error) -> Self {
        AppError::Network(err.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(err: serde_json::Error) -> Self {
        AppError::Internal(format!("JSON error: {}", err))
    }
}

pub type AppResult<T> = Result<T, AppError>;
