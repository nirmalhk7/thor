use ::cef::*;

use super::{active_browser, add_button, refresh_controls, shortcut, theme, with_host, Action};
use crate::workbench::HOME_URL;

const PLACEHOLDER: &str = "Enter a URL or localhost address";
const CERTIFICATE: &str = "Verified HTTPS certificate";

wrap_button_delegate! {
    struct CertificateIndicatorDelegate {}
    impl ViewDelegate {}
    impl ButtonDelegate {}
}

#[derive(Clone)]
pub(super) struct Omnibox {
    preview: LabelButton,
    editor: Textfield,
    lock: LabelButton,
}

impl Omnibox {
    pub(super) fn create(row: &Panel, layout: &BoxLayout) -> anyhow::Result<Self> {
        let mut lock_delegate = CertificateIndicatorDelegate::new();
        let lock = label_button_create(Some(&mut lock_delegate), Some(&CefString::from("")))
            .ok_or_else(|| anyhow::anyhow!("CEF certificate indicator unavailable"))?;
        lock.set_accessible_name(Some(&CefString::from(CERTIFICATE)));
        lock.set_tooltip_text(Some(&CefString::from(CERTIFICATE)));
        lock.set_background_color(theme::FIELD);
        lock.set_focusable(0);
        let lock_size = Size {
            width: 24,
            height: theme::FIELD_HEIGHT,
        };
        lock.set_minimum_size(Some(&lock_size));
        lock.set_maximum_size(Some(&lock_size));
        if let Some(mut image) = theme::icon(theme::Icon::Lock, theme::ICON) {
            lock.set_image(ButtonState::NORMAL, Some(&mut image));
        }
        lock.set_visible(0);
        row.add_child_view(Some(&mut View::from(&lock)));

        let panel =
            panel_create(None).ok_or_else(|| anyhow::anyhow!("CEF address surface unavailable"))?;
        panel.set_to_fill_layout();
        panel.set_background_color(theme::FIELD);
        let preview = add_button(&panel, PLACEHOLDER, Action::FocusAddress)
            .ok_or_else(|| anyhow::anyhow!("CEF address display unavailable"))?;
        preview.set_horizontal_alignment(HorizontalAlignment::RIGHT);
        preview.set_background_color(theme::FIELD);
        preview.set_minimum_size(Some(&address_size(150)));
        preview.set_maximum_size(Some(&address_size(0)));
        preview.set_insets(Some(&Insets {
            right: 8,
            ..Default::default()
        }));
        preview.set_focusable(1);

        let mut delegate = AddressDelegate::new();
        let editor = textfield_create(Some(&mut delegate))
            .ok_or_else(|| anyhow::anyhow!("CEF address editor unavailable"))?;
        editor.set_accessible_name(Some(&CefString::from("Address")));
        editor.set_placeholder_text(Some(&CefString::from(PLACEHOLDER)));
        editor.set_font_list(Some(&CefString::from(theme::FONT)));
        editor.set_background_color(theme::FIELD);
        editor.set_visible(0);
        panel.add_child_view(Some(&mut View::from(&editor)));
        row.add_child_view(Some(&mut View::from(&panel)));
        layout.set_flex_for_view(Some(&mut View::from(&panel)), 1);
        Ok(Self {
            preview,
            editor,
            lock,
        })
    }

    pub(super) fn set_address(&self, url: &str) {
        let text = if url == HOME_URL { "" } else { url };
        self.editor.set_text(Some(&CefString::from(text)));
        let display = if text.is_empty() { PLACEHOLDER } else { text };
        self.preview.set_text(Some(&CefString::from(display)));
        self.preview.set_enabled_text_colors(if text.is_empty() {
            theme::MUTED
        } else {
            theme::TEXT
        });
    }

    pub(super) fn focus(&self) {
        // Dismissing an overlay can change native focus. Finish that before
        // requesting the editor, especially when Cmd+L came from Find.
        super::find::close(false);
        if self.editor.is_visible() == 0 {
            let preview = CefString::from(&self.preview.text()).to_string();
            let text = if preview == PLACEHOLDER { "" } else { &preview };
            self.editor.set_text(Some(&CefString::from(text)));
            self.editor.set_visible(1);
            self.preview.set_visible(0);
        }
        self.lock.set_visible(0);
        self.editor.request_focus();
        self.editor.select_all(0);
    }

    fn blur(&self) {
        self.preview.set_visible(1);
        self.editor.set_visible(0);
        refresh_controls();
    }

    pub(super) fn refresh(&self, identity: &str, browser: Option<&Browser>) {
        let name = format!("Address — {identity} identity");
        self.editor
            .set_accessible_name(Some(&CefString::from(name.as_str())));
        let preview = CefString::from(&self.preview.text()).to_string();
        let display_name = if preview == PLACEHOLDER {
            name
        } else {
            format!("{name} · {preview}")
        };
        self.preview
            .set_accessible_name(Some(&CefString::from(display_name.as_str())));
        self.lock.set_visible(i32::from(
            self.editor.is_visible() == 0
                && browser.is_some_and(|browser| verified_certificate(browser, &preview)),
        ));
    }
}

fn address_size(width: i32) -> Size {
    Size {
        width,
        height: theme::FIELD_HEIGHT,
    }
}

fn verified_certificate(browser: &Browser, address: &str) -> bool {
    if browser.is_loading() != 0 || !address.starts_with("https://") {
        return false;
    }
    let Some(entry) = browser
        .host()
        .and_then(|host| host.visible_navigation_entry())
    else {
        return false;
    };
    let frame_url = browser
        .main_frame()
        .map(|frame| CefString::from(&frame.url()).to_string());
    if entry.is_valid() == 0
        || frame_url.as_deref() != Some(address)
        || CefString::from(&entry.url()).to_string() != address
    {
        return false;
    }
    entry.sslstatus().is_some_and(|status| {
        valid_certificate_status(
            status.is_secure_connection() != 0 && status.x509_certificate().is_some(),
            status.cert_status(),
            status.content_status(),
        )
    })
}

fn valid_certificate_status(
    verified: bool,
    certificate: CertStatus,
    content: SslContentStatus,
) -> bool {
    // These are informational flags rather than certificate validation errors.
    let informational = CertStatus::IS_EV.get_raw() | CertStatus::REV_CHECKING_ENABLED.get_raw();
    verified
        && certificate.get_raw() & !informational == 0
        && content.get_raw() == SslContentStatus::NORMAL_CONTENT.get_raw()
}

wrap_textfield_delegate! {
    struct AddressDelegate {}
    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size { address_size(400) }
        fn minimum_size(&self, _view: Option<&mut View>) -> Size { address_size(150) }
        fn on_focus(&self, _view: Option<&mut View>) { super::palette::dismiss(); }
        fn on_blur(&self, _view: Option<&mut View>) {
            if let Some(omnibox) = with_host(|host| host.omnibox.clone()).flatten() {
                omnibox.blur();
            }
        }
    }
    impl TextfieldDelegate {
        fn on_key_event(&self, textfield: Option<&mut Textfield>, event: Option<&KeyEvent>) -> i32 {
            let (Some(textfield), Some(event)) = (textfield, event) else { return 0; };
            if shortcut(event) == 1 { return 1; }
            if !matches!(event.type_, KeyEventType::RAWKEYDOWN | KeyEventType::KEYDOWN) || event.windows_key_code != 13 { return 0; }
            let url = CefString::from(&textfield.text()).to_string();
            let url = crate::workbench::navigation_url(&url);
            if let Some(frame) = active_browser().and_then(|browser| browser.main_frame()) {
                frame.load_url(Some(&CefString::from(url.as_str())));
            }
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_verified_certificates_with_secure_content_get_a_lock() {
        let normal = SslContentStatus::NORMAL_CONTENT;
        assert!(valid_certificate_status(true, CertStatus::NONE, normal));
        assert!(valid_certificate_status(true, CertStatus::IS_EV, normal));
        assert!(!valid_certificate_status(false, CertStatus::NONE, normal));
        assert!(!valid_certificate_status(
            true,
            CertStatus::AUTHORITY_INVALID,
            normal
        ));
        assert!(!valid_certificate_status(
            true,
            CertStatus::DATE_INVALID,
            normal
        ));
        assert!(!valid_certificate_status(
            true,
            CertStatus::NONE,
            SslContentStatus::RAN_INSECURE_CONTENT
        ));
    }
}
