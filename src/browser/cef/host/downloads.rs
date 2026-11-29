use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ::cef::*;
use serde_json::{json, Value};

use crate::api::CancellationToken;
use crate::workbench::export::{self, ExportKind};

type Completion = Box<dyn FnOnce(Result<Value, String>) + Send>;

struct ExportRequest {
    bytes: Vec<u8>,
    cancel: CancellationToken,
    complete: Completion,
}

pub(super) fn save_export(
    browser: Option<Browser>,
    kind: ExportKind,
    document: Value,
    cancel: CancellationToken,
    complete: Completion,
) {
    let Some(host) = browser.and_then(|browser| browser.host()) else {
        complete(Err("The native save dialog is unavailable.".into()));
        return;
    };
    let bytes = match export::prepare(&document) {
        Ok(bytes) => bytes,
        Err(error) => {
            complete(Err(error));
            return;
        }
    };
    let mut dialog = ExportDialog::new(Arc::new(Mutex::new(Some(ExportRequest {
        bytes,
        cancel,
        complete,
    }))));
    let file_name = CefString::from(kind.file_name());
    let title = CefString::from("Save API export");
    let mut filters = CefStringList::new();
    filters.append(".json");
    host.run_file_dialog(
        FileDialogMode::SAVE,
        Some(&title),
        Some(&file_name),
        Some(&mut filters),
        Some(&mut dialog),
    );
}

fn chosen_path(paths: Option<&mut CefStringList>) -> Option<PathBuf> {
    let list: sys::cef_string_list_t = paths?.into();
    let mut name = sys::cef_string_t {
        str_: std::ptr::null_mut(),
        length: 0,
        dtor: None,
    };
    // The borrowed list belongs to CEF. Release only the copied string.
    unsafe {
        if list.is_null()
            || sys::cef_string_list_size(list) != 1
            || sys::cef_string_list_value(list, 0, &mut name) != 1
        {
            return None;
        }
        let path = CefString::from(&name as *const sys::cef_string_t).to_string();
        sys::cef_string_utf16_clear(&mut name);
        (!path.is_empty()).then(|| PathBuf::from(path))
    }
}

wrap_run_file_dialog_callback! {
    struct ExportDialog { request: Arc<Mutex<Option<ExportRequest>>> }
    impl RunFileDialogCallback {
        fn on_file_dialog_dismissed(&self, paths: Option<&mut CefStringList>) {
            let Some(request) = self.request.lock().unwrap().take() else { return };
            let Some(path) = chosen_path(paths) else {
                (request.complete)(Ok(json!({"saved":false})));
                return;
            };
            tokio::task::spawn_blocking(move || {
                if request.cancel.is_cancelled() {
                    return;
                }
                let result = export::save(&path, &request.bytes)
                    .map(|()| json!({"saved":true,"path":path}))
                    .map_err(|error| format!("Could not save API export: {error}"));
                (request.complete)(result);
            });
        }
    }
}

wrap_download_handler! {
    pub(super) struct SiteDownloads;
    impl DownloadHandler {
        fn can_download(&self, _browser: Option<&mut Browser>, url: Option<&CefString>, _method: Option<&CefString>) -> i32 {
            i32::from(url.and_then(|url| reqwest::Url::parse(&url.to_string()).ok()).is_some_and(|url| {
                matches!(url.scheme(), "http" | "https" | "blob" | "data")
            }))
        }
        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            _item: Option<&mut DownloadItem>,
            _suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> i32 {
            if let Some(callback) = callback {
                // CEF owns the filename and lets the user choose the destination.
                callback.cont(None, 1);
                1
            } else {
                0
            }
        }
        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            item: Option<&mut DownloadItem>,
            _callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = item.filter(|item| item.is_valid() == 1) else { return };
            if item.is_complete() == 1 {
                let path = CefString::from(&item.full_path()).to_string();
                let file = Path::new(&path).file_name().and_then(|file| file.to_str()).unwrap_or("file");
                notice(&format!("Download saved: {file}"), &path);
            } else if item.is_canceled() == 1 {
                notice("Download cancelled", "Download cancelled");
            } else if item.is_interrupted() == 1 {
                notice("Download interrupted", "The download could not be completed");
            }
        }
    }
}

fn notice(message: &str, detail: &str) {
    let Some(window) = super::with_host(|host| host.window.clone()).flatten() else {
        return;
    };
    let mut delegate = NoticeLabel::new();
    let Some(label) = label_button_create(Some(&mut delegate), Some(&CefString::from(message)))
    else {
        return;
    };
    label.set_font_list(Some(&CefString::from(super::theme::FONT)));
    label.set_enabled(0);
    label.set_text_color(ButtonState::DISABLED, super::theme::TEXT);
    label.set_tooltip_text(Some(&CefString::from(detail)));
    label.set_minimum_size(Some(&Size {
        width: 240,
        height: 30,
    }));
    label.set_maximum_size(Some(&Size {
        width: 380,
        height: 30,
    }));
    label.set_background_color(super::theme::DRAWER);
    let Some(overlay) =
        window.add_overlay_view(Some(&mut View::from(&label)), DockingMode::BOTTOM_RIGHT, 0)
    else {
        return;
    };
    overlay.set_insets(Some(&Insets {
        right: 12,
        bottom: 12,
        ..Default::default()
    }));
    overlay.set_visible(1);
    let mut timer = DismissNotice::new(overlay);
    if post_delayed_task(ThreadId::UI, Some(&mut timer), 8000) != 1 {
        timer.execute();
    }
}

wrap_button_delegate! {
    struct NoticeLabel {}
    impl ViewDelegate {}
    impl ButtonDelegate {}
}

wrap_task! {
    struct DismissNotice { overlay: OverlayController }
    impl Task {
        fn execute(&self) {
            if self.overlay.is_valid() == 1 { self.overlay.destroy(); }
        }
    }
}
