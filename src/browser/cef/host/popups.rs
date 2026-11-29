use ::cef::*;

use super::{activate, commands, expiry, palette, with_host, TabClient, TabViewDelegate};

pub(super) struct PendingPopup {
    page: u64,
    client: usize,
    foreground: bool,
}

pub(super) fn reserve(
    opener: u64,
    popup_id: i32,
    disposition: WindowOpenDisposition,
    client: Option<&mut Option<Client>>,
) -> i32 {
    let Some(client) = client else { return 1 };
    let accepted = with_host(|host| {
        if host.closing
            || !host.views.contains_key(&opener)
            || host.popups.contains_key(&(opener, popup_id))
        {
            return false;
        }
        let Ok(page) = host.session.open_popup(opener) else {
            return false;
        };
        let replacement = TabClient::new(page);
        host.popups.insert(
            (opener, popup_id),
            PendingPopup {
                page,
                client: replacement.get_raw() as usize,
                foreground: disposition != WindowOpenDisposition::NEW_BACKGROUND_TAB,
            },
        );
        *client = Some(replacement);
        true
    })
    .unwrap_or(false);
    i32::from(!accepted)
}

pub(super) fn delegate(opener: u64, client: Option<&mut Client>) -> Option<BrowserViewDelegate> {
    let address = client?.get_raw() as usize;
    with_host(|host| {
        host.popups.iter().find_map(|((source, _), popup)| {
            (*source == opener && address == popup.client).then(|| TabViewDelegate::new(popup.page))
        })
    })
    .flatten()
}

pub(super) fn attach(opener: u64, view: Option<&mut BrowserView>) -> i32 {
    let Some(view) = view else { return 1 };
    let browser = view.browser().and_then(|browser| browser.host());
    let client = browser
        .as_ref()
        .and_then(|browser| browser.client())
        .map(|client| client.get_raw() as usize);
    let attached = with_host(|host| {
        if host.closing {
            return None;
        }
        let key = host.popups.iter().find_map(|(&key, popup)| {
            (key.0 == opener && Some(popup.client) == client).then_some(key)
        })?;
        let content = host.content.clone()?;
        let popup = host.popups.remove(&key)?;
        let foreground = popup.foreground && host.session.active_tab() == Some(opener);
        host.views.insert(popup.page, view.clone());
        Some((popup.page, foreground, content))
    })
    .flatten();
    let Some((page, foreground, content)) = attached else {
        if let Some(browser) = browser {
            browser.close_browser(1);
        }
        return 1;
    };
    // Attach the original CEF popup so opener policy and the original request
    // are preserved. The assigned client owns this page's callbacks.
    view.set_visible(i32::from(foreground));
    content.add_child_view(Some(&mut View::from(&*view)));
    if foreground {
        palette::close();
        activate(page);
    } else {
        commands::publish();
        expiry::schedule();
    }
    palette::refresh_sites();
    1
}

pub(super) fn aborted(opener: u64, popup_id: i32) {
    with_host(|host| {
        if let Some(popup) = host.popups.remove(&(opener, popup_id)) {
            if let Ok(Some(identity)) = host.session.close_tab(popup.page) {
                host.contexts.remove(&identity);
            }
        }
    });
}

pub(super) fn page_closed(page: u64) {
    let pending = with_host(|host| {
        host.popups
            .iter()
            .filter_map(|(&key, popup)| (key.0 == page || popup.page == page).then_some(key))
            .collect::<Vec<_>>()
    })
    .unwrap_or_default();
    for (opener, popup_id) in pending {
        aborted(opener, popup_id);
    }
}
