use std::cell::RefCell;

use ::cef::*;

use super::{active_browser, theme, with_host};

thread_local! {
    static FIND: RefCell<Option<FindBar>> = const { RefCell::new(None) };
}

struct FindBar {
    page: u64,
    browser_id: i32,
    overlay: OverlayController,
    input: Textfield,
    status: LabelButton,
    previous: LabelButton,
    next: LabelButton,
    search: Search,
}

#[derive(Default)]
struct Search {
    query: String,
    previous_id: Option<i32>,
    latest_id: Option<i32>,
    count: i32,
    ordinal: i32,
    finished: bool,
    requested_initial_selection: bool,
}

impl Search {
    fn set_query(&mut self, query: String) -> bool {
        if self.query == query {
            return false;
        }
        *self = Self {
            previous_id: self.latest_id.or(self.previous_id),
            query,
            ..Default::default()
        };
        true
    }

    fn record(&mut self, id: i32, count: i32, ordinal: i32, finished: bool) -> bool {
        if self.query.is_empty()
            || self.previous_id.is_some_and(|previous| id <= previous)
            || self.latest_id.is_some_and(|latest| id < latest)
        {
            return false;
        }
        self.latest_id = Some(id);
        if count >= 0 {
            self.count = count;
        }
        if ordinal > 0 {
            self.ordinal = ordinal;
        } else if count == 0 {
            self.ordinal = 0;
        }
        self.finished = finished;
        true
    }

    fn label(&self) -> String {
        if self.query.is_empty() {
            "Enter text".into()
        } else if !self.finished {
            "Searching…".into()
        } else if self.count == 0 {
            "No matches".into()
        } else if self.ordinal <= 0 {
            format!("{} matches", self.count)
        } else {
            format!("{} of {}", self.ordinal, self.count)
        }
    }
}

pub(super) fn open() {
    if let Some(input) = FIND.with(|cell| cell.borrow().as_ref().map(|bar| bar.input.clone())) {
        input.request_focus();
        input.select_all(0);
        return;
    }
    let Some((page, window)) =
        with_host(|host| Some((host.session.active_tab()?, host.window.clone()?))).flatten()
    else {
        return;
    };
    let Some(browser) = active_browser() else {
        return;
    };
    let Some(panel) = panel_create(None) else {
        return;
    };
    panel.set_background_color(theme::DRAWER);
    let Some(layout) = panel.set_to_box_layout(Some(&BoxLayoutSettings {
        horizontal: 1,
        cross_axis_alignment: AxisAlignment::CENTER,
        between_child_spacing: 4,
        inside_border_insets: Insets {
            top: 5,
            bottom: 5,
            left: 8,
            right: 6,
        },
        ..Default::default()
    })) else {
        return;
    };
    let mut delegate = InputDelegate::new();
    let Some(input) = textfield_create(Some(&mut delegate)) else {
        return;
    };
    input.set_accessible_name(Some(&CefString::from("Find in page")));
    input.set_placeholder_text(Some(&CefString::from("Find in page")));
    input.set_background_color(theme::FIELD);
    input.set_font_list(Some(&CefString::from(theme::FONT)));
    panel.add_child_view(Some(&mut View::from(&input)));
    layout.set_flex_for_view(Some(&mut View::from(&input)), 1);

    let Some(status) = button(&panel, "Enter text", "Find matches", FindAction::Close, 100) else {
        return;
    };
    status.set_enabled(0);
    status.set_text_color(ButtonState::DISABLED, theme::MUTED);
    let Some(previous) = button(&panel, "↑", "Previous match", FindAction::Previous, 27) else {
        return;
    };
    let Some(next) = button(&panel, "↓", "Next match", FindAction::Next, 27) else {
        return;
    };
    let Some(_) = button(&panel, "×", "Close Find in Page", FindAction::Close, 27) else {
        return;
    };
    previous.set_enabled(0);
    next.set_enabled(0);

    let Some(overlay) =
        window.add_overlay_view(Some(&mut View::from(&panel)), DockingMode::TOP_RIGHT, 1)
    else {
        return;
    };
    overlay.set_insets(Some(&Insets {
        top: theme::TOOLBAR_HEIGHT + 8,
        right: 10,
        ..Default::default()
    }));
    FIND.with(|cell| {
        *cell.borrow_mut() = Some(FindBar {
            page,
            browser_id: browser.identifier(),
            overlay: overlay.clone(),
            input: input.clone(),
            status,
            previous,
            next,
            search: Search::default(),
        });
    });
    overlay.set_visible(1);
    input.request_focus();
}

fn button(
    panel: &Panel,
    caption: &str,
    name: &str,
    action: FindAction,
    width: i32,
) -> Option<LabelButton> {
    let mut delegate = ButtonDelegateImpl::new(action);
    let button = label_button_create(Some(&mut delegate), Some(&CefString::from(caption)))?;
    button.set_accessible_name(Some(&CefString::from(name)));
    button.set_tooltip_text(Some(&CefString::from(name)));
    button.set_background_color(theme::DRAWER);
    button.set_enabled_text_colors(theme::TEXT);
    button.set_font_list(Some(&CefString::from(theme::FONT)));
    let size = Size {
        width,
        height: theme::FIELD_HEIGHT,
    };
    button.set_minimum_size(Some(&size));
    button.set_maximum_size(Some(&size));
    panel.add_child_view(Some(&mut View::from(&button)));
    Some(button)
}

pub(super) fn close(restore_focus: bool) {
    if let Some(bar) = FIND.with(|cell| cell.borrow_mut().take()) {
        bar.overlay.destroy();
        if let Some(host) = super::browser(bar.page)
            .filter(|browser| browser.identifier() == bar.browser_id)
            .and_then(|browser| browser.host())
        {
            host.stop_finding(1);
            if restore_focus {
                host.set_focus(1);
            }
        }
    }
}

pub(super) fn switching_to(page: u64) {
    let other = FIND.with(|cell| cell.borrow().as_ref().is_some_and(|bar| bar.page != page));
    if other {
        close(false);
    }
}

pub(super) fn page_changed(page: u64, browser: Option<&Browser>) {
    let matches = FIND.with(|cell| {
        cell.borrow().as_ref().is_some_and(|bar| {
            bar.page == page
                && browser.is_some_and(|browser| browser.identifier() == bar.browser_id)
        })
    });
    if matches {
        close(false);
    }
}

fn show_status(bar: &FindBar) {
    let label = CefString::from(bar.search.label().as_str());
    bar.status.set_text(Some(&label));
    bar.status.set_accessible_name(Some(&label));
    let has_matches = i32::from(bar.search.count > 0);
    bar.next.set_enabled(has_matches);
    bar.previous.set_enabled(has_matches);
}

fn search(forward: bool, advance: bool) {
    let values = FIND.with(|cell| {
        let mut state = cell.borrow_mut();
        let bar = state.as_mut()?;
        if advance {
            if !bar.search.finished || bar.search.count == 0 {
                return None;
            }
            bar.search.finished = false;
        } else if !bar
            .search
            .set_query(CefString::from(&bar.input.text()).to_string())
        {
            return None;
        }
        show_status(bar);
        Some((bar.browser_id, bar.search.query.clone()))
    });
    let Some((browser_id, query)) = values else {
        return;
    };
    let Some(host) = active_browser()
        .filter(|browser| browser.identifier() == browser_id)
        .and_then(|browser| browser.host())
    else {
        return;
    };
    if !advance {
        // Stop the old Chromium find session before starting one for new text.
        host.stop_finding(1);
    }
    if !query.is_empty() {
        host.find(
            Some(&CefString::from(query.as_str())),
            i32::from(forward),
            0,
            i32::from(advance),
        );
    }
}

#[derive(Clone, Copy)]
enum FindAction {
    Previous,
    Next,
    Close,
}

fn queue(action: FindAction) -> i32 {
    let mut task = FindTask::new(action);
    post_task(ThreadId::UI, Some(&mut task))
}

pub(super) fn key(event: &KeyEvent) -> i32 {
    if !matches!(
        event.type_,
        KeyEventType::RAWKEYDOWN | KeyEventType::KEYDOWN
    ) {
        return 0;
    }
    let state = FIND.with(|cell| cell.borrow().as_ref().map(|bar| bar.input.has_focus() == 1));
    match (event.windows_key_code, state) {
        (27, Some(_)) => queue(FindAction::Close),
        (13, Some(true))
            if event.modifiers & sys::cef_event_flags_t::EVENTFLAG_SHIFT_DOWN.0 != 0 =>
        {
            queue(FindAction::Previous)
        }
        (13, Some(true)) => queue(FindAction::Next),
        _ => 0,
    }
}

wrap_find_handler! {
    pub(super) struct Results;
    impl FindHandler {
        fn on_find_result(&self, browser: Option<&mut Browser>, identifier: i32, count: i32, _rect: Option<&Rect>, ordinal: i32, final_update: i32) {
            let select_first_match = FIND.with(|cell| {
                let mut state = cell.borrow_mut();
                let Some(bar) = state.as_mut() else { return false; };
                if !browser.is_some_and(|browser| browser.identifier() == bar.browser_id)
                    || !bar.search.record(identifier, count, ordinal, final_update != 0)
                { return false; }
                show_status(bar);
                let search = &mut bar.search;
                if search.finished && search.count > 0 && search.ordinal == 0 && !search.requested_initial_selection {
                    search.requested_initial_selection = true;
                    true
                } else {
                    false
                }
            });
            if select_first_match { queue(FindAction::Next); }
        }
    }
}

wrap_button_delegate! {
    struct ButtonDelegateImpl { action: FindAction }
    impl ViewDelegate {}
    impl ButtonDelegate {
        fn on_button_pressed(&self, _button: Option<&mut Button>) { queue(self.action); }
    }
}

wrap_textfield_delegate! {
    struct InputDelegate {}
    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size { Size { width: 196, height: theme::FIELD_HEIGHT } }
    }
    impl TextfieldDelegate {
        fn on_after_user_action(&self, _field: Option<&mut Textfield>) { search(true, false); }
        fn on_key_event(&self, _field: Option<&mut Textfield>, event: Option<&KeyEvent>) -> i32 { event.map_or(0, super::shortcut) }
    }
}

wrap_task! {
    struct FindTask { action: FindAction }
    impl Task {
        fn execute(&self) {
            match self.action {
                FindAction::Close => close(true),
                FindAction::Previous => search(false, true),
                FindAction::Next => search(true, true),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_stale_updates_cannot_replace_the_current_match() {
        let mut find = Search::default();
        assert!(!find.record(5, 2, 1, true));
        assert!(find.set_query("fixture".into()));
        assert_eq!(find.label(), "Searching…");
        assert!(find.record(8, 3, 1, true));
        assert!(find.record(8, 3, 0, true));
        assert!(!find.record(7, 0, 0, true));
        assert_eq!(find.label(), "1 of 3");
        assert!(find.record(9, -1, 2, true));
        assert_eq!(find.label(), "2 of 3");
        assert!(find.set_query("new fixture".into()));
        assert!(!find.record(9, 3, 2, true));
        assert!(find.record(10, 4, 1, true));
        assert!(find.set_query("".into()));
        assert!(!find.record(9, 3, 2, true));
        assert_eq!(find.label(), "Enter text");
    }
}
