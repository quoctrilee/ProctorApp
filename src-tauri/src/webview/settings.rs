// WebView2 settings configuration
// Controls DevTools, context menus, accelerator keys, status bar, zoom control, etc.

pub struct WebviewSettings {
    pub dev_mode: bool,
    pub allow_devtools: bool,
    pub allow_context_menus: bool,
    pub allow_zoom: bool,
}

impl WebviewSettings {
    pub fn new(dev_mode: bool) -> Self {
        Self {
            dev_mode,
            allow_devtools: dev_mode,
            allow_context_menus: dev_mode,
            allow_zoom: false,
        }
    }
}
