use crate::browser::session::{BrowserSession, TabSummary};
use crate::dx::cmd_palette::{PaletteItem, PaletteItemType};
use crate::workbench::{self, AI_URL, API_URL, HOME_URL, SECURITY_URL, TOOLS_URL, UTILITIES_URL};

pub(super) fn item(
    id: &str,
    title: &str,
    url: &str,
    category: &str,
    kind: PaletteItemType,
) -> PaletteItem {
    PaletteItem::new(id, title, kind, url, None, None, category, None)
}

pub(super) fn sites(session: &BrowserSession, bookmarks: Vec<PaletteItem>) -> Vec<PaletteItem> {
    let mut items: Vec<_> = session
        .sites_summaries()
        .into_iter()
        .map(open_page_item)
        .collect();
    if let Some(active) = session.active_tab() {
        if let Ok(history) = session.history(active) {
            items.extend(history.iter().rev().enumerate().map(|(index, visit)| {
                item(
                    &format!("history_{index}"),
                    if visit.title.is_empty() {
                        &visit.url
                    } else {
                        &visit.title
                    },
                    &visit.url,
                    "This tab’s history",
                    PaletteItemType::TabHistory,
                )
            }));
        }
    }
    items.extend(bookmarks);
    items
}

fn open_page_item(tab: TabSummary) -> PaletteItem {
    let title = match (tab.title.is_empty(), tab.url.is_empty()) {
        (true, true) => "New page",
        (true, false) => &tab.url,
        (false, _) => &tab.title,
    };
    let mut page = item(
        &format!("tab_{}", tab.target.id),
        title,
        &tab.url,
        if tab.pinned {
            "Pinned page"
        } else {
            "Open page"
        },
        PaletteItemType::Tab,
    );
    page.badge = tab.pinned.then(|| "Pinned".into());
    page
}

pub(super) fn toolbox() -> Vec<PaletteItem> {
    let mut items: Vec<_> = [
        (
            "control_center",
            "Developer Control Center",
            TOOLS_URL,
            "144 engineer features",
        ),
        (
            "utilities",
            "Developer utilities",
            UTILITIES_URL,
            "Convert, generate, and inspect local data",
        ),
        ("api", "API workspace", API_URL, "Request editor"),
        (
            "ai_request",
            "Inspect an AI request",
            AI_URL,
            "Pasted request JSON",
        ),
        (
            "security",
            "Security analyzers",
            SECURITY_URL,
            "Headers, JWT, response diff",
        ),
        (
            "web3_call",
            "Inspect an Ethereum call",
            crate::workbench::WEB3_URL,
            "Pasted eth_call JSON",
        ),
        ("extensions", "Extensions", "", "Browser"),
        ("inspect", "Inspect page", "", "Current page"),
        ("bookmark", "Bookmark current page", "", "Saved to Thor"),
        ("new_tab", "New tab", HOME_URL, "Browse"),
    ]
    .into_iter()
    .map(|(id, title, url, category)| {
        let mut entry = item(id, title, url, category, PaletteItemType::Action);
        match id {
            "api" => entry.badge = Some("replay request; resend request; send HTTP request".into()),
            "ai_request" => {
                entry.badge = Some("count prompt tokens; llm request; inspect model request".into())
            }
            _ => {}
        }
        if id == "web3_call" {
            entry.badge = Some("decode calldata; decode balanceof; inspect eth_call".into());
        }
        entry
    })
    .collect();
    let mut headers = item(
        "headers",
        "Security headers",
        &format!("{SECURITY_URL}#headers"),
        "Pasted headers",
        PaletteItemType::Action,
    );
    headers.badge = Some("inspect headers; analyze response headers".into());
    items.push(headers);
    let mut jwt = item(
        "jwt",
        "JWT inspector",
        &format!("{SECURITY_URL}#jwt"),
        "Pasted token",
        PaletteItemType::Action,
    );
    jwt.badge = Some("jwt parser; decode jwt; json web token".into());
    items.push(jwt);
    items.extend(workbench::utilities().iter().map(|utility| {
        let mut entry = item(
            &format!("utility_{}", utility.id),
            &utility.name,
            &format!("{UTILITIES_URL}#{}", utility.id),
            &utility.category,
            PaletteItemType::Action,
        );
        entry.badge = Some(utility.keywords.clone());
        entry
    }));
    items.extend(
        crate::AppState::global()
            .features()
            .registry()
            .all()
            .iter()
            .map(|feature| {
                let mut entry = item(
                    &format!("feature_{}", feature.slug),
                    &feature.name,
                    &format!("{TOOLS_URL}#{}", feature.slug),
                    &format!("{} · Pasted JSON", feature.category.as_str()),
                    PaletteItemType::Action,
                );
                if feature.slug == "perf-budgets" {
                    entry.category = "Performance · Pasted measurements".into();
                    entry.badge = Some("measure load; measure page load; check web vitals".into());
                }
                if feature.slug == "contract-testing" {
                    entry.category = "QA · Pasted contract and response JSON".into();
                    entry.badge = Some("verify response contract; test response schema".into());
                }
                entry
            }),
    );
    items
}

pub(super) fn security() -> Vec<PaletteItem> {
    [
        ("headers", "Security headers", "Pasted headers"),
        ("jwt", "JWT inspector", "Pasted token"),
        ("diff", "Response diff", "Pasted HTTP snapshots"),
    ]
    .into_iter()
    .map(|(id, title, detail)| {
        item(
            id,
            title,
            &format!("{SECURITY_URL}#{id}"),
            detail,
            PaletteItemType::Action,
        )
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbox_search_finds_tasks_and_describes_their_input() {
        use crate::dx::cmd_palette::{CmdPalette, CmdPaletteMode};

        let mut palette = CmdPalette::new(CmdPaletteMode::SettingsMenu);
        palette.set_items(toolbox());
        for (query, destination, input) in [
            ("replay request", "thor://workbench/api", "Request editor"),
            (
                "base64 text and files",
                "thor://workbench/utilities#base64",
                "Text and encoding",
            ),
            ("jwt parser", "thor://workbench/security#jwt", "Pasted token"),
            ("count prompt tokens", super::AI_URL, "Pasted request JSON"),
            (
                "inspect headers",
                "thor://workbench/security#headers",
                "Pasted headers",
            ),
            (
                "measure load",
                "thor://workbench/tools#perf-budgets",
                "Pasted measurements",
            ),
            (
                "verify response contract",
                "thor://workbench/tools#contract-testing",
                "Pasted contract and response JSON",
            ),
        ] {
            palette.set_query(query.into());
            let matches = palette.search();
            let first = matches
                .first()
                .unwrap_or_else(|| panic!("No match for {query}"));
            assert_eq!(first.path_or_url, destination, "{query}");
            assert!(
                first.category.contains(input),
                "{query}: {}",
                first.category
            );
        }

        palette.set_query("decode calldata".into());
        let first = &palette.search()[0];
        assert_eq!(first.path_or_url, crate::workbench::WEB3_URL);
        assert_eq!(first.category, "Pasted eth_call JSON");

        palette.set_query("inspect page".into());
        assert!(palette.search()[0].category.contains("Current page"));
    }

    #[test]
    fn security_drawer_opens_the_matching_offline_analyzer() {
        let items = security();
        for (title, url) in [
            ("Security headers", "thor://workbench/security#headers"),
            ("JWT inspector", "thor://workbench/security#jwt"),
            ("Response diff", "thor://workbench/security#diff"),
        ] {
            assert!(items
                .iter()
                .any(|item| item.title == title && item.path_or_url == url));
        }
    }
}
