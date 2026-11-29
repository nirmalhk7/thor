use ::cef::*;

use super::{refresh_sites_selecting, theme, Mode, MENU};
use crate::dx::bookmarks::BookmarkStore;
use crate::dx::cmd_palette::{PaletteItem, PaletteItemType};

pub(super) struct BookmarkEditor {
    actions: Panel,
    edit: Panel,
    title: Textfield,
    editing: Option<String>,
}

impl BookmarkEditor {
    pub(super) fn build(panel: &Panel) -> anyhow::Result<Self> {
        fn row() -> anyhow::Result<(Panel, BoxLayout)> {
            let row = panel_create(None).ok_or_else(|| anyhow::anyhow!("No bookmark controls"))?;
            let layout = row
                .set_to_box_layout(Some(&BoxLayoutSettings {
                    horizontal: 1,
                    cross_axis_alignment: AxisAlignment::CENTER,
                    between_child_spacing: 6,
                    ..Default::default()
                }))
                .ok_or_else(|| anyhow::anyhow!("No bookmark controls layout"))?;
            row.set_visible(0);
            Ok((row, layout))
        }

        let (actions, _) = row()?;
        button(&actions, "Rename…", "Rename bookmark", Action::Begin)?;
        button(&actions, "Remove", "Remove bookmark", Action::Remove)?;
        let (edit, layout) = row()?;
        let mut delegate = TitleDelegate::new();
        let title = textfield_create(Some(&mut delegate))
            .ok_or_else(|| anyhow::anyhow!("No bookmark title field"))?;
        title.set_accessible_name(Some(&CefString::from("Bookmark title")));
        title.set_font_list(Some(&CefString::from(theme::FONT)));
        title.set_background_color(theme::FIELD);
        edit.add_child_view(Some(&mut View::from(&title)));
        layout.set_flex_for_view(Some(&mut View::from(&title)), 1);
        button(&edit, "Save", "Save bookmark title", Action::Save)?;
        button(&edit, "Cancel", "Cancel bookmark rename", Action::Cancel)?;
        for mut view in [View::from(&actions), View::from(&edit)] {
            panel.add_child_view(Some(&mut view));
        }
        Ok(Self {
            actions,
            edit,
            title,
            editing: None,
        })
    }

    pub(super) fn sync(&self, selected: Option<&PaletteItem>) {
        self.actions.set_visible(i32::from(
            self.editing.is_none() && selected.is_some_and(is_bookmark),
        ));
        self.edit.set_visible(i32::from(self.editing.is_some()));
    }
}

fn is_bookmark(item: &PaletteItem) -> bool {
    item.item_type == PaletteItemType::Bookmark
}

fn button(panel: &Panel, title: &str, accessible_name: &str, action: Action) -> anyhow::Result<()> {
    let mut delegate = BookmarkButton::new(action);
    let button = label_button_create(Some(&mut delegate), Some(&CefString::from(title)))
        .ok_or_else(|| anyhow::anyhow!("No bookmark button"))?;
    button.set_accessible_name(Some(&CefString::from(accessible_name)));
    button.set_enabled_text_colors(theme::TEXT);
    button.set_font_list(Some(&CefString::from(theme::FONT)));
    button.set_focusable(1);
    button.set_background_color(theme::FIELD);
    panel.add_child_view(Some(&mut View::from(&button)));
    Ok(())
}

#[derive(Clone, Copy)]
enum Action {
    Begin,
    Remove,
    Save,
    Cancel,
}

pub(super) fn key(event: &KeyEvent) -> bool {
    let action = MENU.with(|cell| {
        let state = cell.borrow();
        let editor = state.as_ref()?.bookmark_editor.as_ref()?;
        editor.editing.as_ref()?;
        match event.windows_key_code {
            27 => Some(Action::Cancel),
            13 if editor.title.has_focus() == 1 => Some(Action::Save),
            _ => None,
        }
    });
    action.is_some_and(|action| {
        defer(action);
        true
    })
}

pub(super) fn rename_selected() -> bool {
    let available = MENU.with(|cell| {
        cell.borrow().as_ref().is_some_and(|menu| {
            menu.mode == Mode::Sites && menu.matches.get(menu.selected).is_some_and(is_bookmark)
        })
    });
    if available {
        defer(Action::Begin);
    }
    available
}

fn defer(action: Action) {
    let selected = MENU.with(|cell| {
        let state = cell.borrow();
        let menu = state.as_ref()?;
        let editor = menu.bookmark_editor.as_ref()?;
        match action {
            Action::Begin | Action::Remove => {
                let selected = menu
                    .matches
                    .get(menu.selected)
                    .filter(|item| is_bookmark(item))?;
                Some((selected.id.clone(), selected.title.clone()))
            }
            Action::Save | Action::Cancel => Some((
                editor.editing.clone()?,
                CefString::from(&editor.title.text()).to_string(),
            )),
        }
    });
    if let Some((id, title)) = selected {
        let mut task = BookmarkTask::new(action, id, title);
        if post_task(ThreadId::UI, Some(&mut task)) != 1 {
            crate::thor_warn!("thor::cef", "CEF rejected bookmark action");
        }
    }
}

fn apply(action: Action, id: &str, title: &str) {
    let controls = MENU.with(|cell| {
        let state = cell.borrow();
        let menu = state.as_ref()?;
        let editor = menu.bookmark_editor.as_ref()?;
        match action {
            Action::Begin | Action::Remove => {
                let selected = menu.matches.get(menu.selected)?;
                if selected.id != id || !is_bookmark(selected) || editor.editing.is_some() {
                    return None;
                }
            }
            Action::Save | Action::Cancel if editor.editing.as_deref() != Some(id) => return None,
            _ => {}
        }
        Some((menu.search.clone(), editor.title.clone()))
    });
    let Some((search, title_field)) = controls else {
        return;
    };

    if matches!(action, Action::Begin) {
        change_editing(Some(id.to_owned()));
        title_field.set_text(Some(&CefString::from(title)));
        title_field.request_focus();
        title_field.select_all(0);
        return;
    }

    let result = match action {
        Action::Remove => BookmarkStore::open().and_then(|mut store| store.remove(id)),
        Action::Save => BookmarkStore::open().and_then(|mut store| store.rename(id, title)),
        Action::Cancel => Ok(true),
        Action::Begin => unreachable!(),
    };
    if let Err(error) = &result {
        let message = if error.kind() == std::io::ErrorKind::InvalidInput {
            "Enter a bookmark title"
        } else {
            "Could not update bookmark"
        };
        super::footer_message(message);
        return;
    }

    change_editing(None);
    refresh_sites_selecting(matches!(action, Action::Save | Action::Cancel).then_some(id));
    search.request_focus();
    match result {
        Ok(false) => super::footer_message("Bookmark is no longer available"),
        Ok(true) if matches!(action, Action::Remove) => super::footer_message("Bookmark removed"),
        Ok(true) if matches!(action, Action::Save) => super::footer_message("Bookmark renamed"),
        _ => {}
    }
}

fn change_editing(id: Option<String>) {
    MENU.with(|cell| {
        if let Some(menu) = cell.borrow_mut().as_mut() {
            if let Some(editor) = menu.bookmark_editor.as_mut() {
                editor.editing = id;
            }
        }
    });
    super::refresh();
}

wrap_button_delegate! {
    struct BookmarkButton { action: Action }
    impl ViewDelegate {}
    impl ButtonDelegate {
        fn on_button_pressed(&self, _button: Option<&mut Button>) { defer(self.action); }
    }
}

wrap_textfield_delegate! {
    struct TitleDelegate {}
    impl ViewDelegate {}
    impl TextfieldDelegate {
        fn on_key_event(&self, _textfield: Option<&mut Textfield>, event: Option<&KeyEvent>) -> i32 {
            event.map_or(0, super::key)
        }
    }
}

wrap_task! {
    struct BookmarkTask { action: Action, id: String, title: String }
    impl Task {
        fn execute(&self) { apply(self.action, &self.id, &self.title); }
    }
}
