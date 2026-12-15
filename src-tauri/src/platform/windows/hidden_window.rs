// Win32 Hidden Message Window
// Top-level hidden window (WS_POPUP | WS_EX_TOOLWINDOW) for receiving broadcast messages.
// Note: NOT HWND_MESSAGE, because HWND_MESSAGE windows do not receive broadcast messages
// like WM_CLIPBOARDUPDATE, WM_DISPLAYCHANGE, WM_DEVICECHANGE, WM_WTSSESSION_CHANGE, WM_POWERBROADCAST.

use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::broadcast;
use windows::core::PCWSTR;
use windows::Win32::Devices::Usb::GUID_DEVINTERFACE_USB_DEVICE;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{AddClipboardFormatListener, RemoveClipboardFormatListener};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    PostMessageW, PostQuitMessage, RegisterClassExW, TranslateMessage, UnregisterClassW,
    RegisterDeviceNotificationW, UnregisterDeviceNotification, DEV_BROADCAST_DEVICEINTERFACE_W,
    DBT_DEVICEARRIVAL, DBT_DEVICEREMOVECOMPLETE, DBT_DEVTYP_DEVICEINTERFACE, DEVICE_NOTIFY_WINDOW_HANDLE,
    WM_TIMECHANGE,
    MSG, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
    WM_CLIPBOARDUPDATE, WM_CLOSE, WM_DESTROY, WM_DEVICECHANGE, WM_DISPLAYCHANGE,
    WM_POWERBROADCAST, WM_WTSSESSION_CHANGE,
};

// Standard Win32 power management constants
pub const PBT_APMSUSPEND: usize = 0x0004;
pub const PBT_APMRESUMESUSPEND: usize = 0x0007;
pub const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;

// Standard Win32 WTS session constants
pub const WTS_CONSOLE_CONNECT: usize = 0x1;
pub const WTS_CONSOLE_DISCONNECT: usize = 0x2;
pub const WTS_REMOTE_CONNECT: usize = 0x3;
pub const WTS_REMOTE_DISCONNECT: usize = 0x4;
pub const WTS_SESSION_LOGON: usize = 0x5;
pub const WTS_SESSION_LOGOFF: usize = 0x6;
pub const WTS_SESSION_LOCK: usize = 0x7;
pub const WTS_SESSION_UNLOCK: usize = 0x8;
pub const WTS_SESSION_REMOTE_CONTROL: usize = 0x9;

/// Messages routed from the Win32 hidden window
#[derive(Debug, Clone)]
pub enum Win32Message {
    ClipboardUpdate,
    DisplayChange { width: u32, height: u32 },
    UsbChange { attached: bool },
    TimeChange,
    WtsSessionChange { event_type: usize, session_id: usize },
    PowerBroadcast { event_type: usize },
}

pub type MessageHandler = Arc<dyn Fn(&Win32Message) + Send + Sync + 'static>;

static BROADCAST_TX: OnceLock<broadcast::Sender<Win32Message>> = OnceLock::new();
static HANDLERS: OnceLock<Mutex<Vec<MessageHandler>>> = OnceLock::new();
static HIDDEN_WINDOW_STATE: OnceLock<Mutex<Option<HiddenWindowState>>> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SendHwnd(pub HWND);
// SAFETY: HWND is a Win32 window handle, safe to pass across threads for PostMessage etc.
unsafe impl Send for SendHwnd {}
unsafe impl Sync for SendHwnd {}

struct HiddenWindowState {
    hwnd: SendHwnd,
    thread_handle: Option<std::thread::JoinHandle<()>>,
}

fn get_broadcast_tx() -> &'static broadcast::Sender<Win32Message> {
    BROADCAST_TX.get_or_init(|| {
        let (tx, _rx) = broadcast::channel(256);
        tx
    })
}

fn get_handlers() -> &'static Mutex<Vec<MessageHandler>> {
    HANDLERS.get_or_init(|| Mutex::new(Vec::new()))
}

fn get_state() -> &'static Mutex<Option<HiddenWindowState>> {
    HIDDEN_WINDOW_STATE.get_or_init(|| Mutex::new(None))
}

fn route_message(msg: Win32Message) {
    let _ = get_broadcast_tx().send(msg.clone());

    if let Ok(handlers) = get_handlers().lock() {
        for handler in handlers.iter() {
            handler(&msg);
        }
    }
}

/// Subscribe to Win32 broadcast messages via a tokio broadcast receiver
pub fn subscribe() -> broadcast::Receiver<Win32Message> {
    ensure_hidden_window_running();
    get_broadcast_tx().subscribe()
}

/// Register a direct callback handler for Win32 messages
pub fn register_handler<F>(handler: F)
where
    F: Fn(&Win32Message) + Send + Sync + 'static,
{
    ensure_hidden_window_running();
    if let Ok(mut handlers) = get_handlers().lock() {
        handlers.push(Arc::new(handler));
    }
}

// Window procedure for hidden window
unsafe extern "system" fn hidden_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            tracing::debug!("Hidden window received WM_CLIPBOARDUPDATE");
            route_message(Win32Message::ClipboardUpdate);
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            let width = (lparam.0 & 0xFFFF) as u32;
            let height = ((lparam.0 >> 16) & 0xFFFF) as u32;
            tracing::debug!(width = width, height = height, "Hidden window received WM_DISPLAYCHANGE");
            route_message(Win32Message::DisplayChange { width, height });
            LRESULT(0)
        }
        WM_DEVICECHANGE => {
            if matches!(wparam.0 as u32, DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE)
                && lparam.0 != 0
            {
                // The notification contains a DEV_BROADCAST_HDR before the class-specific data.
                let header = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::DEV_BROADCAST_HDR);
                if header.dbch_devicetype == DBT_DEVTYP_DEVICEINTERFACE
                    && header.dbch_size as usize >= std::mem::size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>()
                {
                    let interface = &*(lparam.0 as *const DEV_BROADCAST_DEVICEINTERFACE_W);
                    if interface.dbcc_classguid == GUID_DEVINTERFACE_USB_DEVICE {
                        route_message(Win32Message::UsbChange {
                            attached: wparam.0 as u32 == DBT_DEVICEARRIVAL,
                        });
                    }
                }
            }
            LRESULT(1)
        }
        WM_TIMECHANGE => {
            route_message(Win32Message::TimeChange);
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE => {
            let event_type = wparam.0;
            let session_id = lparam.0 as usize;
            tracing::debug!(event_type = event_type, session_id = session_id, "Hidden window received WM_WTSSESSION_CHANGE");
            route_message(Win32Message::WtsSessionChange {
                event_type,
                session_id,
            });
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            let event_type = wparam.0;
            tracing::debug!(event_type = event_type, "Hidden window received WM_POWERBROADCAST");
            route_message(Win32Message::PowerBroadcast { event_type });
            LRESULT(1)
        }
        WM_CLOSE => {
            // SAFETY: DestroyWindow properly closes the window and triggers WM_DESTROY
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: Removing clipboard listener on window destroy
            let _ = RemoveClipboardFormatListener(hwnd);
            // SAFETY: Unregistering session notification on window destroy
            let _ = WTSUnRegisterSessionNotification(hwnd);
            // SAFETY: Posting quit message to terminate thread message loop
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => {
            // SAFETY: Forward unhandled messages to default window proc
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

/// Ensure the hidden window thread is active and listening
pub fn ensure_hidden_window_running() {
    let state_lock = get_state();
    let mut guard = match state_lock.lock() {
        Ok(g) => g,
        Err(_) => return,
    };

    if guard.is_some() {
        return;
    }

    let (hwnd_tx, hwnd_rx) = std::sync::mpsc::channel::<Option<SendHwnd>>();

    let thread_handle = std::thread::Builder::new()
        .name("win32-hidden-window".to_string())
        .spawn(move || {
            let class_name: Vec<u16> = "ProctorApp_HiddenWindow\0".encode_utf16().collect();
            let window_name: Vec<u16> = "ProctorApp_HiddenMsgWindow\0".encode_utf16().collect();

            // SAFETY: Getting module handle for registering window class
            let hinstance = unsafe { GetModuleHandleW(None) }.unwrap_or_default();

            let wnd_class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(hidden_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };

            // SAFETY: Registering hidden window class
            let _ = unsafe { RegisterClassExW(&wnd_class) };

            // SAFETY: Creating hidden top-level window (NOT HWND_MESSAGE per clipboard update requirement)
            let hwnd_res = unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    PCWSTR(class_name.as_ptr()),
                    PCWSTR(window_name.as_ptr()),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    hinstance,
                    None,
                )
            };

            let hwnd = match hwnd_res {
                Ok(h) if !h.0.is_null() => h,
                _ => {
                    tracing::error!("Failed to create hidden Win32 window");
                    let _ = hwnd_tx.send(None);
                    return;
                }
            };

            // SAFETY: Registering clipboard format listener for WM_CLIPBOARDUPDATE
            unsafe {
                let _ = AddClipboardFormatListener(hwnd);
            }

            // SAFETY: Registering session notification for WM_WTSSESSION_CHANGE
            unsafe {
                let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
            }

            let filter = DEV_BROADCAST_DEVICEINTERFACE_W {
                dbcc_size: std::mem::size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32,
                dbcc_devicetype: DBT_DEVTYP_DEVICEINTERFACE.0,
                dbcc_classguid: GUID_DEVINTERFACE_USB_DEVICE,
                ..Default::default()
            };
            let usb_notification = unsafe {
                RegisterDeviceNotificationW(
                    windows::Win32::Foundation::HANDLE(hwnd.0),
                    (&filter as *const DEV_BROADCAST_DEVICEINTERFACE_W).cast(),
                    DEVICE_NOTIFY_WINDOW_HANDLE,
                )
            };
            if let Err(error) = &usb_notification {
                tracing::warn!(%error, "Cannot register USB device notifications");
            }
            let _ = hwnd_tx.send(Some(SendHwnd(hwnd)));

            tracing::info!("Win32 hidden message window created successfully");

            // Run standard message loop
            let mut msg = MSG::default();
            // SAFETY: GetMessageW retrieves messages for the window on this thread
            while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
                // SAFETY: Translate and dispatch message to wndproc
                unsafe {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            if let Ok(handle) = usb_notification {
                let _ = unsafe { UnregisterDeviceNotification(handle) };
            }
            // SAFETY: Unregistering window class after message loop exits
            unsafe {
                let _ = UnregisterClassW(PCWSTR(class_name.as_ptr()), hinstance);
            }

            tracing::info!("Win32 hidden message window thread terminated");
        });

    let thread_handle = match thread_handle {
        Ok(h) => h,
        Err(e) => {
            tracing::error!("Failed to spawn hidden window thread: {}", e);
            return;
        }
    };

    let hwnd = match hwnd_rx.recv() {
        Ok(Some(h)) => h,
        _ => {
            tracing::error!("Did not receive HWND from hidden window thread");
            return;
        }
    };

    *guard = Some(HiddenWindowState {
        hwnd,
        thread_handle: Some(thread_handle),
    });
}

/// Stop the hidden message window and join its thread
pub fn stop_hidden_window() {
    let state_lock = get_state();
    let mut guard = match state_lock.lock() {
        Ok(g) => g,
        Err(_) => return,
    };

    if let Some(mut state) = guard.take() {
        // SAFETY: Post WM_CLOSE message to trigger window cleanup and thread exit
        unsafe {
            let _ = PostMessageW(state.hwnd.0, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(handle) = state.thread_handle.take() {
            let _ = handle.join();
        }
    }
}
