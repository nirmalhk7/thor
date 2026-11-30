//! Trusted tool surface and shared commands. External pages never reach this API.

mod ai;
mod commands;
pub(crate) mod export;
mod feature_inputs;
mod persistence;
mod web3;

pub use commands::{Workbench, WorkbenchCommand};

pub const AI_URL: &str = "thor://workbench/ai";
pub const API_URL: &str = "thor://workbench/api";
pub const HOME_URL: &str = "thor://workbench/";
pub const SECURITY_URL: &str = "thor://workbench/security";
pub const TOOLS_URL: &str = "thor://workbench/tools";
pub const UTILITIES_URL: &str = "thor://workbench/utilities";
pub const WEB3_URL: &str = "thor://workbench/web3";
pub const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

#[derive(serde::Deserialize)]
pub(crate) struct Utility {
    pub id: String,
    pub name: String,
    pub category: String,
    pub keywords: String,
}

const UTILITIES_JSON: &str = include_str!("utilities.json");
const UTILITIES_SCRIPT: &str =
    concat!("globalThis.thorUtilities = ", include_str!("utilities.json"), ";");

pub(crate) fn utilities() -> &'static [Utility] {
    static CATALOG: std::sync::OnceLock<Vec<Utility>> = std::sync::OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(UTILITIES_JSON).expect("valid embedded utility catalog")
    })
}

pub fn navigation_url(input: &str) -> String {
    let input = input.trim();
    if input.is_empty() {
        return HOME_URL.into();
    }
    if input.contains("://") || input.starts_with("about:") {
        return input.into();
    }
    let host = input
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let local = ["localhost", "127.0.0.1", "[::1]"]
        .into_iter()
        .any(|candidate| is_host_or_port(host.as_str(), candidate));
    format!("{}://{input}", if local { "http" } else { "https" })
}

fn is_host_or_port(host: &str, candidate: &str) -> bool {
    host == candidate
        || host
            .strip_prefix(candidate)
            .is_some_and(|suffix| suffix.starts_with(':'))
}

pub fn is_tool_document(url: &str, main_frame: bool) -> bool {
    main_frame
        && trusted_url(url).is_some_and(|url| {
            matches!(
                url.path(),
                "/ai" | "/api" | "/security" | "/tools" | "/web3"
            )
        })
}

pub fn command_allowed(url: &str, main_frame: bool, command: &WorkbenchCommand) -> bool {
    if !is_tool_document(url, main_frame) {
        return false;
    }
    if matches!(command, WorkbenchCommand::Web3InspectCall { .. }) {
        return trusted_url(url).is_some_and(|url| url.path() == "/web3");
    }
    trusted_url(url).is_some_and(|url| match url.path() {
        "/tools" => matches!(
            command,
            WorkbenchCommand::FeatureList | WorkbenchCommand::FeatureInvoke { .. }
        ),
        "/ai" => matches!(command, WorkbenchCommand::AiInspectRequest { .. }),
        "/security" => matches!(command, WorkbenchCommand::SecurityAnalyze { .. }),
        "/api" => matches!(
            command,
            WorkbenchCommand::ApiSend { .. }
                | WorkbenchCommand::ApiExport { .. }
                | WorkbenchCommand::SecretStore { .. }
                | WorkbenchCommand::ProjectList
                | WorkbenchCommand::ProjectCreate { .. }
                | WorkbenchCommand::RequestList { .. }
                | WorkbenchCommand::RequestOpen { .. }
                | WorkbenchCommand::RequestSave { .. }
        ),
        _ => false,
    })
}

fn trusted_url(url: &str) -> Option<reqwest::Url> {
    let url = reqwest::Url::parse(url).ok()?;
    if url.scheme() != "thor" || url.host_str() != Some("workbench") {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
        return None;
    }
    Some(url)
}

pub struct Asset {
    pub mime: &'static str,
    pub bytes: &'static [u8],
}

pub fn asset(url: &str) -> Option<Asset> {
    let url = trusted_url(url)?;
    let (mime, bytes): (_, &[u8]) = match url.path() {
        "/" => ("text/html", include_bytes!("home.html")),
        "/ai" => ("text/html", include_bytes!("ai.html")),
        "/json-inspector.js" => ("text/javascript", include_bytes!("json-inspector.js")),
        "/ai.js" => ("text/javascript", include_bytes!("ai.js")),
        "/api" => ("text/html", include_bytes!("api.html")),
        "/security" => ("text/html", include_bytes!("security.html")),
        "/tools" => ("text/html", include_bytes!("tools.html")),
        "/tools.js" => ("text/javascript", include_bytes!("tools.js")),
        "/utilities" => ("text/html", include_bytes!("utilities.html")),
        "/utilities-catalog.js" => ("text/javascript", UTILITIES_SCRIPT.as_bytes()),
        "/utilities.css" => ("text/css", include_bytes!("utilities.css")),
        "/utilities-core.js" => (
            "text/javascript",
            include_bytes!("utilities-core.js"),
        ),
        "/utilities-formats.js" => (
            "text/javascript",
            include_bytes!("utilities-formats.js"),
        ),
        "/utilities-text.js" => (
            "text/javascript",
            include_bytes!("utilities-text.js"),
        ),
        "/utilities-crypto.js" => (
            "text/javascript",
            include_bytes!("utilities-crypto.js"),
        ),
        "/utilities-web.js" => (
            "text/javascript",
            include_bytes!("utilities-web.js"),
        ),
        "/utilities-development.js" => (
            "text/javascript",
            include_bytes!("utilities-development.js"),
        ),
        "/utilities-vendor-formats.js" => (
            "text/javascript",
            include_bytes!("utilities-vendor-formats.js"),
        ),
        "/utilities-vendor-text.js" => (
            "text/javascript",
            include_bytes!("utilities-vendor-text.js"),
        ),
        "/utilities-vendor-crypto.js" => (
            "text/javascript",
            include_bytes!("utilities-vendor-crypto.js"),
        ),
        "/utilities-vendor-web.js" => (
            "text/javascript",
            include_bytes!("utilities-vendor-web.js"),
        ),
        "/utilities-vendor-emoji.js" => (
            "text/javascript",
            include_bytes!("utilities-vendor-emoji.js"),
        ),
        "/utilities-vendor-password-common.js" => (
            "text/javascript",
            include_bytes!("utilities-vendor-password-common.js"),
        ),
        "/utilities-vendor-pdf.js" => (
            "text/javascript",
            include_bytes!("utilities-vendor-pdf.js"),
        ),
        "/utilities-vendor-mime.js" => (
            "text/javascript",
            include_bytes!("utilities-vendor-mime.js"),
        ),
        "/utilities-pdf.js" => ("text/javascript", include_bytes!("utilities-pdf.js")),
        "/utilities.js" => ("text/javascript", include_bytes!("utilities.js")),
        "/web3" => ("text/html", include_bytes!("web3.html")),
        "/web3.js" => ("text/javascript", include_bytes!("web3.js")),
        "/workspace.css" => ("text/css", include_bytes!("workspace.css")),
        "/workspace.js" => ("text/javascript", include_bytes!("workspace.js")),
        "/security.js" => ("text/javascript", include_bytes!("security.js")),
        "/workbench.css" => ("text/css", include_bytes!("workbench.css")),
        "/workbench.js" => ("text/javascript", include_bytes!("workbench.js")),
        "/api-collections.js" => ("text/javascript", include_bytes!("api-collections.js")),
        _ => return None,
    };
    Some(Asset { mime, bytes })
}
