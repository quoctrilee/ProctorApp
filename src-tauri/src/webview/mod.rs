// Exam WebView management (M5)

pub mod bridge;
pub mod exam_window;
pub mod origin;
pub mod settings;

pub use bridge::WebviewBridge;
pub use exam_window::{create_exam_window, ExamWindowHandle};
pub use origin::OriginMatcher;
pub use settings::WebviewSettings;
