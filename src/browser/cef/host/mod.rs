use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

use ::cef::*;

use crate::browser::identities;
use crate::browser::session::BrowserSession;

mod actions;
mod commands;
mod devtools;
mod downloads;
mod expiry;
mod find;
mod page_activity;
mod palette;
mod popups;
mod theme;
mod workspace;

use crate::workbench::HOME_URL;
use ::cef::wrapper::message_router::{BrowserSideRouter, MessageRouterBrowserSideHandlerCallbacks};
use actions::perform;
use std::sync::Arc;

struct Host {
    session: BrowserSession,
    cache_root: PathBuf,
    window: Option<Window>,
    content: Option<Panel>,
    address: Option<Textfield>,
    identity_button: Option<LabelButton>,
    identities_unavailable: bool,
    back: Option<LabelButton>,
    forward: Option<LabelButton>,
    tools: Option<Arc<BrowserSideRouter>>,
    browser_state_bridge: Option<crate::mcp::server::BrowserStateBridge>,
    contexts: HashMap<u64, RequestContext>,
    views: HashMap<u64, BrowserView>,
    popups: HashMap<(u64, i32), popups::PendingPopup>,
    closing: bool,
    expiry_task_deadline: Option<std::time::Instant>,
    snapshots:
        Option<tokio::sync::watch::Sender<crate::engine::engine_coordinator::BrowserSnapshot>>,
    devtools: devtools::DevTools,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

pub(super) fn prepare(cache_root: PathBuf) {
    HOST.with(|cell| {
        *cell.borrow_mut() = Some(Host {
            session: BrowserSession::default(),
            cache_root,
            window: None,
            content: None,
            address: None,
            identity_button: None,
            identities_unavailable: false,
            back: None,
            forward: None,
            tools: None,
            browser_state_bridge: None,
            contexts: HashMap::new(),
            views: HashMap::new(),
            popups: HashMap::new(),
            closing: false,
            expiry_task_deadline: None,
            snapshots: None,
            devtools: devtools::DevTools::default(),
        })
    });
}

pub(super) fn release() {
    let host = HOST.with(|cell| cell.borrow_mut().take());
    drop(host);
    crate::AppState::global().tab_history().clear_all_history();
}

fn with_host<T>(f: impl FnOnce(&mut Host) -> T) -> Option<T> {
    HOST.with(|cell| cell.borrow_mut().as_mut().map(f))
}

fn browser(id: u64) -> Option<Browser> {
    with_host(|host| host.views.get(&id).and_then(|view| view.browser())).flatten()
}

fn active_browser() -> Option<Browser> {
    with_host(|host| host.session.active_tab())
        .flatten()
        .and_then(browser)
}

fn new_tab(identity: u64, url: &str) -> anyhow::Result<u64> {
    let (id, mut context, content) = with_host(|host| -> anyhow::Result<_> {
        let disposable = host.session.identity(identity)?.disposable;
        if !host.contexts.contains_key(&identity) {
            let cache = if disposable {
                String::new()
            } else {
                let path = identities::cache_path(&host.cache_root, identity);
                std::fs::create_dir_all(&path)?;
                anyhow::ensure!(
                    path.canonicalize()? == path,
                    "Identity storage path is an alias"
                );
                path.to_str()
                    .ok_or_else(|| anyhow::anyhow!("Invalid identity storage path"))?
                    .to_owned()
            };
            let settings = RequestContextSettings {
                cache_path: CefString::from(cache.as_str()),
                persist_session_cookies: i32::from(!disposable),
                ..Default::default()
            };
            let context = request_context_create_context(Some(&settings), None)
                .ok_or_else(|| anyhow::anyhow!("CEF identity context creation failed"))?;
            anyhow::ensure!(
                CefString::from(&context.cache_path()).to_string() == cache,
                "CEF could not open identity storage"
            );
            workspace::register_context(&context)?;
            host.contexts.insert(identity, context);
        }
        let content = host
            .content
            .clone()
            .ok_or_else(|| anyhow::anyhow!("CEF window unavailable"))?;
        let id = host.session.open_tab(identity)?;
        Ok((id, host.contexts[&identity].clone(), content))
    })
    .ok_or_else(|| anyhow::anyhow!("CEF host unavailable"))??;
    create_page_view(id, url, &mut context, &content, true)?;
    Ok(id)
}

fn create_page_view(
    id: u64,
    url: &str,
    context: &mut RequestContext,
    content: &Panel,
    foreground: bool,
) -> anyhow::Result<()> {
    let mut client = TabClient::new(id);
    let mut delegate = TabViewDelegate::new(id);
    let view = browser_view_create(
        Some(&mut client),
        Some(&CefString::from(url)),
        Some(&BrowserSettings::default()),
        None,
        Some(context),
        Some(&mut delegate),
    );
    let Some(view) = view else {
        with_host(|host| host.session.close_tab(id));
        anyhow::bail!("CEF browser creation failed");
    };
    view.set_visible(i32::from(foreground));
    with_host(|host| host.views.insert(id, view.clone()));
    content.add_child_view(Some(&mut View::from(&view)));
    if foreground {
        activate(id);
    } else {
        commands::publish();
        expiry::schedule();
    }
    Ok(())
}

fn activate(id: u64) {
    let Some(Some((views, address, url))) = with_host(|host| {
        host.session.activate(id).ok()?;
        let views: Vec<_> = host
            .views
            .iter()
            .map(|(key, view)| (*key, view.clone()))
            .collect();
        let url = host
            .session
            .history(id)
            .ok()?
            .back()
            .map(|entry| entry.url.clone())
            .unwrap_or_default();
        Some((views, host.address.clone(), url))
    }) else {
        return;
    };
    find::switching_to(id);
    for (key, view) in views {
        view.set_visible(i32::from(key == id));
        if key == id {
            view.request_focus();
        }
    }
    if let Some(address) = address {
        address.set_text(Some(&CefString::from(display_address(&url))));
    }
    refresh_controls();
    commands::publish();
    expiry::schedule();
}

fn display_address(url: &str) -> &str {
    if url == HOME_URL {
        ""
    } else {
        url
    }
}

fn refresh_controls() {
    let current = active_browser();
    with_host(|host| {
        if let Some(back) = &host.back {
            back.set_enabled(current.as_ref().map_or(0, |browser| browser.can_go_back()));
        }
        if let Some(forward) = &host.forward {
            forward.set_enabled(
                current
                    .as_ref()
                    .map_or(0, |browser| browser.can_go_forward()),
            );
        }
        let identity = host
            .session
            .active_tab()
            .and_then(|id| host.session.tab_identity(id).ok())
            .and_then(|id| host.session.identity(id).ok())
            .map(|identity| identity.name.as_str())
            .unwrap_or("Default");
        if let Some(address) = &host.address {
            address.set_accessible_name(Some(&CefString::from(
                format!("Address — {identity} identity").as_str(),
            )));
        }
        if let Some(button) = &host.identity_button {
            let name = CefString::from(format!("Browsing identity — {identity}").as_str());
            button.set_accessible_name(Some(&name));
            button.set_tooltip_text(Some(&name));
            let label: String = identity.chars().take(14).collect();
            let label = if label.len() < identity.len() {
                format!("{label}… ▾")
            } else {
                format!("{label} ▾")
            };
            button.set_text(Some(&CefString::from(label.as_str())));
        }
    });
}

#[derive(Clone)]
pub(super) enum Action {
    Back,
    Forward,
    Reload,
    New,
    Close,
    Home,
    Inspect,
    Find,
    FocusAddress,
    NextTab,
    PreviousTab,
    Sites,
    Toolbox,
    Identities,
    OpenTool(String),
}

fn add_button(panel: &Panel, title: &str, action: Action) -> Option<LabelButton> {
    let mut delegate = ControlDelegate::new(action);
    let button = label_button_create(Some(&mut delegate), Some(&CefString::from(title)))?;
    button.set_accessible_name(Some(&CefString::from(title)));
    button.set_tooltip_text(Some(&CefString::from(title)));
    button.set_font_list(Some(&CefString::from(theme::FONT)));
    button.set_enabled_text_colors(theme::TEXT);
    button.set_text_color(ButtonState::DISABLED, theme::MUTED);
    button.set_minimum_size(Some(&Size {
        width: 44,
        height: 34,
    }));
    button.set_background_color(theme::CHROME);
    panel.add_child_view(Some(&mut View::from(&button)));
    Some(button)
}

fn add_icon(panel: &Panel, title: &str, icon: theme::Icon, action: Action) -> Option<LabelButton> {
    let button = add_button(panel, "", action)?;
    button.set_accessible_name(Some(&CefString::from(title)));
    button.set_tooltip_text(Some(&CefString::from(title)));
    button.set_minimum_size(Some(&Size {
        width: 24,
        height: 29,
    }));
    button.set_maximum_size(Some(&Size {
        width: 24,
        height: 29,
    }));
    for state in [
        ButtonState::NORMAL,
        ButtonState::HOVERED,
        ButtonState::PRESSED,
        ButtonState::DISABLED,
    ] {
        let color = if state == ButtonState::DISABLED {
            0xff687787
        } else {
            theme::ICON
        };
        if let Some(mut image) = theme::icon(icon, color) {
            button.set_image(state, Some(&mut image));
        }
    }
    Some(button)
}

fn add_shortcut(panel: &Panel, legend: &str, name: &str, action: Action) -> Option<LabelButton> {
    if let Some(button) = add_button(panel, legend, action) {
        button.set_accessible_name(Some(&CefString::from(name)));
        button.set_tooltip_text(Some(&CefString::from(name)));
        button.set_background_color(theme::SHORTCUT_BACKGROUND);
        button.set_font_list(Some(&CefString::from(theme::DETAIL_FONT)));
        button.set_enabled_text_colors(theme::SHORTCUT_TEXT);
        button.set_focusable(1);
        button.set_minimum_size(Some(&Size {
            width: 0,
            height: theme::FIELD_HEIGHT,
        }));
        button.set_maximum_size(Some(&Size {
            width: 0,
            height: theme::FIELD_HEIGHT,
        }));
        button.set_insets(Some(&Insets {
            left: 5,
            right: 5,
            ..Default::default()
        }));
        return Some(button);
    }
    None
}

fn shortcut_action(event: &KeyEvent) -> Option<Action> {
    if !matches!(
        event.type_,
        KeyEventType::RAWKEYDOWN | KeyEventType::KEYDOWN
    ) {
        return None;
    }
    let modifier = if cfg!(target_os = "macos") {
        sys::cef_event_flags_t::EVENTFLAG_COMMAND_DOWN.0
    } else {
        sys::cef_event_flags_t::EVENTFLAG_CONTROL_DOWN.0
    };
    let control = sys::cef_event_flags_t::EVENTFLAG_CONTROL_DOWN.0;
    let shift = sys::cef_event_flags_t::EVENTFLAG_SHIFT_DOWN.0;
    if event.windows_key_code == 9 && event.modifiers & control != 0 {
        return Some(if event.modifiers & shift != 0 {
            Action::PreviousTab
        } else {
            Action::NextTab
        });
    }
    if event.modifiers & modifier == 0 {
        return None;
    }
    match event.windows_key_code {
        75 if event.modifiers & shift != 0 => Some(Action::Toolbox),
        75 => Some(Action::Sites),
        76 => Some(Action::FocusAddress),
        219 if event.modifiers & shift != 0 => Some(Action::PreviousTab),
        221 if event.modifiers & shift != 0 => Some(Action::NextTab),
        73 if event.modifiers & sys::cef_event_flags_t::EVENTFLAG_ALT_DOWN.0 != 0 => {
            Some(Action::Inspect)
        }
        70 if event.modifiers & (sys::cef_event_flags_t::EVENTFLAG_ALT_DOWN.0 | shift) == 0 => {
            Some(Action::Find)
        }
        84 => Some(Action::New),
        87 => Some(Action::Close),
        82 => Some(Action::Reload),
        _ => None,
    }
}

fn shortcut(event: &KeyEvent) -> i32 {
    if palette::key(event) == 1 || find::key(event) == 1 {
        return 1;
    }
    let Some(action) = shortcut_action(event) else {
        return 0;
    };
    // Native delegates may own the control being closed. Finish the input
    // callback before changing its view hierarchy or closing its browser.
    i32::from(queue_action(action))
}

pub(super) fn queue_action(action: Action) -> bool {
    let mut task = ShortcutTask::new(action);
    post_task(ThreadId::UI, Some(&mut task)) == 1
}

wrap_task! {
    struct ShortcutTask {action:Action}
    impl Task {fn execute(&self){perform(&self.action);}}
}

fn update_drag_regions(window: &Window) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let width = (window.size().width - theme::TRAFFIC_LIGHT_SPACE).max(0);
    let strip = |y| DraggableRegion {
        bounds: Rect {
            x: theme::TRAFFIC_LIGHT_SPACE,
            y,
            width,
            height: 3,
        },
        draggable: 1,
    };
    window.set_draggable_regions(Some(&[strip(0), strip(theme::TOOLBAR_HEIGHT - 3)]));
}

fn create_window(window: &Window) -> anyhow::Result<()> {
    theme::apply(window);
    let root = panel_create(None).ok_or_else(|| anyhow::anyhow!("CEF root panel unavailable"))?;
    root.set_background_color(theme::BG);
    let layout = root
        .set_to_box_layout(Some(&BoxLayoutSettings {
            cross_axis_alignment: AxisAlignment::STRETCH,
            ..Default::default()
        }))
        .ok_or_else(|| anyhow::anyhow!("CEF root layout unavailable"))?;
    let toolbar = panel_create(None).ok_or_else(|| anyhow::anyhow!("CEF toolbar unavailable"))?;
    toolbar.set_background_color(theme::CHROME);
    let toolbar_layout = toolbar
        .set_to_box_layout(Some(&BoxLayoutSettings {
            horizontal: 1,
            minimum_cross_axis_size: theme::TOOLBAR_HEIGHT - 6,
            between_child_spacing: 4,
            inside_border_insets: Insets {
                top: 3,
                bottom: 3,
                left: if cfg!(target_os = "macos") {
                    theme::TRAFFIC_LIGHT_SPACE + 7
                } else {
                    10
                },
                right: 10,
            },
            cross_axis_alignment: AxisAlignment::CENTER,
            ..Default::default()
        }))
        .ok_or_else(|| anyhow::anyhow!("CEF toolbar layout unavailable"))?;
    let back = add_icon(&toolbar, "Back", theme::Icon::Back, Action::Back);
    add_icon(&toolbar, "Reload", theme::Icon::Reload, Action::Reload);
    let forward = add_icon(&toolbar, "Forward", theme::Icon::Forward, Action::Forward);
    let omnibox =
        panel_create(None).ok_or_else(|| anyhow::anyhow!("CEF address panel unavailable"))?;
    omnibox.set_background_color(theme::FIELD);
    let omnibox_layout = omnibox
        .set_to_box_layout(Some(&BoxLayoutSettings {
            horizontal: 1,
            between_child_spacing: 3,
            cross_axis_alignment: AxisAlignment::CENTER,
            ..Default::default()
        }))
        .ok_or_else(|| anyhow::anyhow!("CEF address layout unavailable"))?;
    if let Some(home) = add_icon(&omnibox, "Workspace", theme::Icon::Home, Action::Home) {
        let size = Size {
            width: 24,
            height: theme::FIELD_HEIGHT,
        };
        home.set_minimum_size(Some(&size));
        home.set_maximum_size(Some(&size));
        home.set_background_color(theme::FIELD);
    }
    let mut delegate = AddressDelegate::new();
    let address = textfield_create(Some(&mut delegate))
        .ok_or_else(|| anyhow::anyhow!("CEF omnibox unavailable"))?;
    address.set_accessible_name(Some(&CefString::from("Address")));
    address.set_placeholder_text(Some(&CefString::from("Enter a URL or localhost address")));
    address.set_font_list(Some(&CefString::from(theme::FONT)));
    address.set_background_color(theme::FIELD);
    omnibox.add_child_view(Some(&mut View::from(&address)));
    omnibox_layout.set_flex_for_view(Some(&mut View::from(&address)), 1);
    let (toolbox, sites) = if cfg!(target_os = "macos") {
        ("⌘+⇧+K", "⌘+K")
    } else {
        ("Ctrl+Shift+K", "Ctrl+K")
    };
    add_shortcut(&omnibox, toolbox, "Developer toolbox", Action::Toolbox);
    add_shortcut(&omnibox, sites, "Sites", Action::Sites);
    let identity_button = add_shortcut(
        &omnibox,
        "Default ▾",
        "Browsing identity",
        Action::Identities,
    );
    toolbar.add_child_view(Some(&mut View::from(&omnibox)));
    toolbar_layout.set_flex_for_view(Some(&mut View::from(&omnibox)), 1);
    let content =
        panel_create(None).ok_or_else(|| anyhow::anyhow!("CEF content panel unavailable"))?;
    content.set_background_color(theme::BG);
    content.set_to_fill_layout();
    for mut view in [View::from(&toolbar), View::from(&content)] {
        root.add_child_view(Some(&mut view));
    }
    layout.set_flex_for_view(Some(&mut View::from(&content)), 1);
    window.set_to_fill_layout();
    window.add_child_view(Some(&mut View::from(&root)));
    let title = if std::env::args_os().any(|arg| arg == "--developer-mode") {
        "Thor - Developer Mode"
    } else {
        "Thor"
    };
    window.set_title(Some(&CefString::from(title)));
    with_host(|host| {
        host.window = Some(window.clone());
        host.content = Some(content);
        host.address = Some(address);
        host.identity_button = identity_button;
        host.back = back;
        host.forward = forward;
    });
    new_tab(0, HOME_URL)?;
    window.show();
    update_drag_regions(window);
    window.activate();
    Ok(())
}

pub(super) fn close_window() {
    find::close(false);
    palette::close();
    let browsers = with_host(|host| {
        host.closing = true;
        host.views
            .values()
            .filter_map(|view| view.browser())
            .collect::<Vec<_>>()
    })
    .unwrap_or_default();
    if browsers.is_empty() {
        quit_message_loop();
    }
    for browser in browsers {
        if let Some(host) = browser.host() {
            host.close_browser(0);
        }
    }
}

wrap_app! {
    pub(super) struct ThorApp;
    impl App {
        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            if let Some(registrar) = registrar { registrar.add_custom_scheme(Some(&CefString::from("thor")), (SchemeOptions::STANDARD.get_raw() | SchemeOptions::SECURE.get_raw() | SchemeOptions::DISPLAY_ISOLATED.get_raw()) as i32); }
        }
        fn render_process_handler(&self) -> Option<RenderProcessHandler> { Some(workspace::WorkspaceRenderer::new()) }
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(ProcessHandler::new())
        }
    }
}

wrap_browser_process_handler! {
    struct ProcessHandler;
    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            with_host(|host| {
                if let Err(error) = host.session.load_identities(&host.cache_root) {
                    host.identities_unavailable = true;
                    crate::thor_warn!("thor::cef", "Could not load browsing identities: {error}");
                }
            });
            match workspace::start() {
                Ok(tools) => { with_host(|host| host.tools = Some(tools)); }
                Err(error) => { crate::thor_warn!("thor::cef", "Workspace unavailable: {error}"); }
            }
            let engine = commands::start();
            let mut delegate = ThorWindowDelegate::new();
            if window_create_top_level(Some(&mut delegate)).is_none() {
                crate::thor_warn!("thor::cef", "CEF window creation failed");
                quit_message_loop();
                return;
            }
            let directory = crate::paths::thor_data_dir().join("Mcp");
            match crate::mcp::server::BrowserStateBridge::start(engine, &directory) {
                Ok(bridge) => { with_host(|host| host.browser_state_bridge = Some(bridge)); }
                Err(error) => { crate::thor_warn!("thor::mcp", "Browser state bridge unavailable: {error}"); }
            }
        }
    }
}

wrap_window_delegate! {
    struct ThorWindowDelegate {}
    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size { Size { width: 1280, height: 840 } }
        fn minimum_size(&self, _view: Option<&mut View>) -> Size { Size { width: 712, height: 415 } }
    }
    impl PanelDelegate {}
    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            if let Some(window) = window {
                if let Err(error) = create_window(window) {
                    crate::thor_warn!("thor::cef", "Window setup failed: {error}"); close_window();
                }
            }
        }
        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            if with_host(|host| host.views.is_empty()).unwrap_or(true) { return 1; }
            close_window(); 0
        }
        fn on_window_destroyed(&self, _window: Option<&mut Window>) { quit_message_loop(); }
        fn on_window_bounds_changed(&self, window: Option<&mut Window>, _bounds: Option<&Rect>) {
            if let Some(window) = window { update_drag_regions(window); }
            palette::refresh();
        }
        fn on_key_event(&self, _window: Option<&mut Window>, event: Option<&KeyEvent>) -> i32 { event.map_or(0, shortcut) }
        fn with_standard_window_buttons(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn is_frameless(&self, _window: Option<&mut Window>) -> i32 { i32::from(cfg!(target_os = "macos")) }
        fn titlebar_height(&self, _window: Option<&mut Window>, height: Option<&mut f32>) -> i32 {
            if !cfg!(target_os = "macos") { return 0; }
            if let Some(height) = height { *height = theme::TOOLBAR_HEIGHT as f32; }
            1
        }
        fn can_resize(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_maximize(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_minimize(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn window_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::ALLOY }
    }
}

wrap_browser_view_delegate! {
    struct TabViewDelegate { id: u64 }
    impl ViewDelegate {}
    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::ALLOY }
        fn on_browser_created(&self, _view: Option<&mut BrowserView>, browser: Option<&mut Browser>) {
            if let Some(browser) = browser {
                devtools::attach(self.id, browser);
            }
        }
        fn delegate_for_popup_browser_view(&self, _view: Option<&mut BrowserView>, _settings: Option<&BrowserSettings>, client: Option<&mut Client>, is_devtools: i32) -> Option<BrowserViewDelegate> {
            if is_devtools == 1 { return None; }
            popups::delegate(self.id, client)
        }
        fn on_popup_browser_view_created(&self, _view: Option<&mut BrowserView>, popup_view: Option<&mut BrowserView>, is_devtools: i32) -> i32 {
            if is_devtools == 1 { return 0; }
            popups::attach(self.id, popup_view)
        }
    }
}

wrap_client! {
    struct TabClient { id: u64 }
    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(TabLifetime::new(self.id)) }
        fn display_handler(&self) -> Option<DisplayHandler> { Some(TabDisplay::new(self.id)) }
        fn request_handler(&self) -> Option<RequestHandler> { Some(WorkspaceRequest::new(self.id)) }
        fn frame_handler(&self) -> Option<FrameHandler> { Some(page_activity::ActivityFrames::new(self.id)) }
        fn load_handler(&self) -> Option<LoadHandler> { Some(NavigationState::new()) }
        fn keyboard_handler(&self) -> Option<KeyboardHandler> { Some(BrowserKeys::new()) }
        fn download_handler(&self) -> Option<DownloadHandler> { Some(downloads::SiteDownloads::new()) }
        fn find_handler(&self) -> Option<FindHandler> { Some(find::Results::new()) }
        fn on_process_message_received(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, source_process: ProcessId, message: Option<&mut ProcessMessage>) -> i32 {
            if page_activity::receive(self.id, frame.as_deref(), source_process, message.as_deref()) {
                return 1;
            }
            with_host(|host| host.tools.clone()).flatten().map_or(0, |router| i32::from(router.on_process_message_received(browser.cloned(), frame.cloned(), source_process, message.cloned())))
        }
    }
}

wrap_life_span_handler! {
    struct TabLifetime { id: u64 }
    impl LifeSpanHandler {
        fn on_before_popup(&self, source: Option<&mut Browser>, _frame: Option<&mut Frame>, popup_id: i32, _target_url: Option<&CefString>, _target_frame_name: Option<&CefString>, disposition: WindowOpenDisposition, _user_gesture: i32, _features: Option<&PopupFeatures>, _window_info: Option<&mut WindowInfo>, client: Option<&mut Option<Client>>, _settings: Option<&mut BrowserSettings>, _extra_info: Option<&mut Option<DictionaryValue>>, _no_javascript_access: Option<&mut i32>) -> i32 {
            if source.is_none_or(|source| browser(self.id).is_none_or(|browser| browser.identifier() != source.identifier())) { return 1; }
            popups::reserve(self.id, popup_id, disposition, client)
        }
        fn on_before_popup_aborted(&self, _browser: Option<&mut Browser>, popup_id: i32) {
            popups::aborted(self.id, popup_id);
        }
        fn do_close(&self, _browser: Option<&mut Browser>) -> i32 {
            // A tab owns a BrowserView, not the top-level window. Tear down that
            // view once CEF has accepted the close; OnBeforeClose owns cleanup.
            if let Some((Some(panel), Some(view))) = with_host(|host| {
                (host.content.clone(), host.views.remove(&self.id))
            }) {
                panel.remove_child_view(Some(&mut View::from(&view)));
            }
            1
        }
        fn on_before_close(&self, browser: Option<&mut Browser>) {
            find::page_changed(self.id, browser.as_deref());
            popups::page_closed(self.id);
            if let Some(router) = with_host(|host| host.tools.clone()).flatten() { router.on_before_close(browser.cloned()); }
            devtools::close(self.id);
            let removed = with_host(|host| {
                let view = host.views.remove(&self.id);
                let was_active = host.session.active_tab() == Some(self.id);
                if let Ok(Some(identity)) = host.session.close_tab(self.id) { host.contexts.remove(&identity); }
                (host.content.clone(), view, host.session.active_tab(), host.window.clone(), was_active)
            });
            crate::AppState::global().tab_history().clear_tab_history(&self.id.to_string());
            if let Some((panel, view, active, window, was_active)) = removed {
                if let (Some(panel), Some(view)) = (panel, view) { panel.remove_child_view(Some(&mut View::from(&view))); }
                if let Some(active) = active {
                    if was_active { activate(active); } else { commands::publish(); }
                    palette::refresh_sites();
                } else if let Some(window) = window {
                    window.close();
                }
            }
        }
    }
}

wrap_display_handler! {
    struct TabDisplay { id: u64 }
    impl DisplayHandler {
        fn on_address_change(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            if frame.is_none_or(|frame| frame.is_main() == 0) { return; }
            let Some(url) = url else { return; };
            let url = url.to_string();
            let address = with_host(|host| {
                let _ = host.session.record_navigation(self.id, &url, "");
                (host.session.active_tab() == Some(self.id)).then(|| host.address.clone()).flatten()
            }).flatten();
            if let Some(address) = address { address.set_text(Some(&CefString::from(display_address(&url)))); }
            refresh_controls();
            commands::publish();
        }
        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            if let Some(title) = title { with_host(|host| {
                let _ = host.session.update_title(self.id, &title.to_string());
            }); }
        }
    }
}

wrap_button_delegate! {
    struct ControlDelegate { action: Action }
    impl ViewDelegate {}
    impl ButtonDelegate {
        fn on_button_pressed(&self, _button: Option<&mut Button>) {
            if matches!(self.action, Action::Identities) {
                queue_action(self.action.clone());
            } else {
                perform(&self.action);
            }
        }
        fn on_button_state_changed(&self, button: Option<&mut Button>) {
            if matches!(self.action, Action::Sites | Action::Toolbox | Action::Identities) {
                if let Some(button) = button {
                    let color = match button.state() {
                        ButtonState::HOVERED | ButtonState::PRESSED => theme::SHORTCUT_HIGHLIGHT,
                        _ => theme::SHORTCUT_BACKGROUND,
                    };
                    button.set_background_color(color);
                }
            }
        }
    }
}

wrap_textfield_delegate! {
    struct AddressDelegate {}
    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size { Size { width: 400, height: theme::FIELD_HEIGHT } }
        fn minimum_size(&self, _view: Option<&mut View>) -> Size { Size { width: 150, height: theme::FIELD_HEIGHT } }
        fn on_focus(&self, _view: Option<&mut View>) { palette::dismiss(); find::close(false); }
    }
    impl TextfieldDelegate {
        fn on_key_event(&self, textfield: Option<&mut Textfield>, event: Option<&KeyEvent>) -> i32 {
            let (Some(textfield), Some(event)) = (textfield, event) else { return 0; };
            if shortcut(event) == 1 { return 1; }
            if !matches!(event.type_, KeyEventType::RAWKEYDOWN | KeyEventType::KEYDOWN) || event.windows_key_code != 13 { return 0; }
            let url = CefString::from(&textfield.text()).to_string();
            let url = crate::workbench::navigation_url(&url);
            if let Some(frame) = active_browser().and_then(|browser| browser.main_frame()) { frame.load_url(Some(&CefString::from(url.as_str()))); }
            1
        }
    }
}

wrap_request_handler! {
    struct WorkspaceRequest { id: u64 }
    impl RequestHandler {
        fn on_open_urlfrom_tab(&self, browser: Option<&mut Browser>, _frame: Option<&mut Frame>, target_url: Option<&CefString>, disposition: WindowOpenDisposition, user_gesture: i32) -> i32 {
            popups::open_disposition(self.id, browser, target_url, disposition, user_gesture)
        }
        fn on_before_browse(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _request: Option<&mut Request>, _user_gesture: i32, _is_redirect: i32) -> i32 {
            if frame.as_ref().is_some_and(|frame| frame.is_main() == 1) {
                find::page_changed(self.id, browser.as_deref());
            }
            if let Some(router) = with_host(|host| host.tools.clone()).flatten() { router.on_before_browse(browser.cloned(), frame.cloned()); }
            0
        }
        fn on_render_process_terminated(&self, browser: Option<&mut Browser>, _status: TerminationStatus, _error_code: i32, _error_string: Option<&CefString>) {
            with_host(|host| host.session.clear_protection(self.id));
            expiry::schedule();
            if let Some(router) = with_host(|host| host.tools.clone()).flatten() { router.on_render_process_terminated(browser.cloned()); }
        }
    }
}

wrap_load_handler! {
    struct NavigationState;
    impl LoadHandler {
        fn on_loading_state_change(&self, _browser: Option<&mut Browser>, _is_loading: i32, _can_go_back: i32, _can_go_forward: i32) { refresh_controls(); }
    }
}

// CEF wraps the Linux XEvent as a borrowed value; macOS uses an opaque pointer.
// Keep platform ABI differences out of shortcut handling.
wrap_keyboard_handler! {
    struct BrowserKeys;
    impl KeyboardHandler {
        #[cfg(not(target_os = "linux"))]
        fn on_pre_key_event(&self, browser: Option<&mut Browser>, event: Option<&KeyEvent>, _os_event: *mut u8, _is_keyboard_shortcut: Option<&mut i32>) -> i32 {
            browser_key(browser, event)
        }
        #[cfg(target_os = "linux")]
        fn on_pre_key_event(&self, browser: Option<&mut Browser>, event: Option<&KeyEvent>, _os_event: Option<&mut sys::_XEvent>, _is_keyboard_shortcut: Option<&mut i32>) -> i32 {
            browser_key(browser, event)
        }
    }
}

fn browser_key(browser: Option<&mut Browser>, event: Option<&KeyEvent>) -> i32 {
    let Some(event) = event else {
        return 0;
    };
    if shortcut(event) == 1 {
        return 1;
    }
    if cfg!(target_os = "macos")
        && matches!(
            event.type_,
            KeyEventType::KEYDOWN | KeyEventType::RAWKEYDOWN
        )
        && event.modifiers & sys::cef_event_flags_t::EVENTFLAG_COMMAND_DOWN.0 != 0
    {
        if let Some(frame) = browser.and_then(|browser| browser.focused_frame()) {
            match event.windows_key_code {
                65 => frame.select_all(),
                67 => frame.copy(),
                86 => frame.paste(),
                88 => frame.cut(),
                90 if event.modifiers & sys::cef_event_flags_t::EVENTFLAG_SHIFT_DOWN.0 != 0 => {
                    frame.redo()
                }
                90 => frame.undo(),
                _ => return 0,
            }
            return 1;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_and_renderer_keydown_events_share_browser_shortcuts() {
        let modifier = if cfg!(target_os = "macos") {
            sys::cef_event_flags_t::EVENTFLAG_COMMAND_DOWN.0
        } else {
            sys::cef_event_flags_t::EVENTFLAG_CONTROL_DOWN.0
        };
        for type_ in [KeyEventType::KEYDOWN, KeyEventType::RAWKEYDOWN] {
            let event = KeyEvent {
                type_,
                modifiers: modifier,
                windows_key_code: 84,
                ..Default::default()
            };
            assert!(matches!(shortcut_action(&event), Some(Action::New)));
            let event = KeyEvent {
                modifiers: modifier | sys::cef_event_flags_t::EVENTFLAG_SHIFT_DOWN.0,
                windows_key_code: 219,
                ..event
            };
            assert!(matches!(shortcut_action(&event), Some(Action::PreviousTab)));
            let event = KeyEvent {
                modifiers: 0,
                ..event
            };
            assert!(shortcut_action(&event).is_none());
            let event = KeyEvent {
                modifiers: modifier,
                windows_key_code: 75,
                ..event
            };
            assert!(matches!(shortcut_action(&event), Some(Action::Sites)));
            let event = KeyEvent {
                modifiers: modifier | sys::cef_event_flags_t::EVENTFLAG_SHIFT_DOWN.0,
                ..event
            };
            assert!(matches!(shortcut_action(&event), Some(Action::Toolbox)));
        }
        let event = KeyEvent {
            type_: KeyEventType::KEYUP,
            modifiers: modifier,
            windows_key_code: 84,
            ..Default::default()
        };
        assert!(shortcut_action(&event).is_none());
    }
}
