//! Stage already-built Thor executables with their matching CEF framework.
//! This command never invokes a build or fetches a different browser runtime.

#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    use std::path::PathBuf;
    let destination = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("dist/cef"));
    if destination
        .join("Thor.app/Contents/Frameworks/Chromium.app")
        .exists()
    {
        anyhow::bail!("Refusing to package CEF over a legacy Chromium bundle");
    }
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target"))
        .join("release");
    for binary in ["Thor", "thor-labs"] {
        if !target.join(binary).is_file() {
            anyhow::bail!("Missing release executable: {binary}");
        }
    }
    let cef_directory = cef::sys::get_cef_dir()
        .ok_or_else(|| anyhow::anyhow!("Pinned CEF distribution unavailable"))?;
    if !cef_directory
        .join("Chromium Embedded Framework.framework")
        .is_dir()
    {
        anyhow::bail!("Pinned CEF framework is unavailable");
    }
    let info = cef::build_util::mac::BundleInfo::new(
        "Thor",
        "com.nirmalhk7.thor",
        "Thor",
        "en",
        env!("CARGO_PKG_VERSION").parse()?,
    );
    let resources = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let icon = resources.join("mac/Thor.icns");
    if !icon.is_file() {
        anyhow::bail!("Missing app icon: {}", icon.display());
    }
    let app =
        cef::build_util::mac::bundle(&destination, &target, "Thor", "Thor", Some(resources), info)?;
    let info_path = app.join("Contents/Info.plist");
    let mut info = plist::from_file(&info_path)?;
    register_web_links(&mut info);
    plist::to_file_xml(info_path, &info)?;
    std::fs::copy(
        target.join("thor-labs"),
        app.join("Contents/MacOS/thor-labs"),
    )?;
    println!("{}", app.display());
    Ok(())
}

#[cfg(any(target_os = "macos", test))]
fn register_web_links(info: &mut plist::Dictionary) {
    let mut web = plist::Dictionary::new();
    web.insert("CFBundleURLName".into(), "com.nirmalhk7.thor.web".into());
    web.insert("CFBundleTypeRole".into(), "Viewer".into());
    web.insert(
        "CFBundleURLSchemes".into(),
        plist::Value::Array(vec!["http".into(), "https".into()]),
    );
    info.insert(
        "CFBundleURLTypes".into(),
        plist::Value::Array(vec![plist::Value::Dictionary(web)]),
    );
}

#[cfg(not(target_os = "macos"))]
fn main() -> anyhow::Result<()> {
    anyhow::bail!("Thor packaging currently targets macOS");
}

#[cfg(test)]
mod tests {
    #[test]
    fn packaged_app_declares_both_web_schemes() {
        let mut info = plist::Dictionary::new();
        info.insert("CFBundleExecutable".into(), "Thor".into());
        info.insert("CFBundleIconFile".into(), "Thor.icns".into());
        super::register_web_links(&mut info);
        let mut xml = Vec::new();
        plist::to_writer_xml(&mut xml, &info).unwrap();
        let decoded: plist::Dictionary = plist::from_bytes(&xml).unwrap();
        let types = decoded["CFBundleURLTypes"].as_array().unwrap();
        assert_eq!(types.len(), 1);
        let web = types[0].as_dictionary().unwrap();
        assert_eq!(web["CFBundleTypeRole"].as_string(), Some("Viewer"));
        assert_eq!(
            web["CFBundleURLSchemes"].as_array().unwrap(),
            &[plist::Value::from("http"), plist::Value::from("https")]
        );
        assert_eq!(decoded["CFBundleExecutable"].as_string(), Some("Thor"));
        assert_eq!(decoded["CFBundleIconFile"].as_string(), Some("Thor.icns"));
    }
}
