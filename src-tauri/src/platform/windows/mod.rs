// Windows platform utilities
pub mod hidden_window;

pub use hidden_window::{
    ensure_hidden_window_running, register_handler, stop_hidden_window, subscribe,
    MessageHandler, Win32Message,
    PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND,
    WTS_CONSOLE_CONNECT, WTS_CONSOLE_DISCONNECT, WTS_REMOTE_CONNECT, WTS_REMOTE_DISCONNECT,
    WTS_SESSION_LOCK, WTS_SESSION_LOGOFF, WTS_SESSION_LOGON, WTS_SESSION_REMOTE_CONTROL,
    WTS_SESSION_UNLOCK,
};
