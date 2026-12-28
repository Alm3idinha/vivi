//! Extensions page: installed plugin cards with their settings and the downloadable catalog.

use super::*;

/// Docs site with the plugin catalog ("Find more extensions").
pub const CATALOG_URL: &str = "https://plugins.viviplayer.app/";

/// Extensions page (Figma "Add-ons & Scripts") with two tabs:
/// * Installed: one card per plugin (built-in, downloaded package, mpv script) with its
///   ON/OFF toggle, followed by the plugin's own settings while it is enabled;
///   packages also get Update / Roll back / Uninstall buttons.
/// * Browse: the downloadable catalog with Install / Update / Uninstall buttons.
pub(crate) fn extensions(r: &mut Rows) {
    use plugins::packages;
    r.cat("Extensions");
    let tab = packages::with_state(|s| s.tab.clone());
    let tab_key = match tab.as_str() {
        "browse" | "Browse" => "browse",
        _ => "installed",
    };
    let updates = packages::updates();
    r.seg_labeled(
        "ext.tab",
        i18n::tr_mark("Show"),
        i18n::tr_mark("Installed plugins or the downloadable catalog."),
        tab_key,
        &["installed", "browse"],
        &[i18n::tr("Installed"), i18n::tr("Browse")],
    );
    let status = packages::with_state(|s| s.status.clone());
    if !status.is_empty() {
        r.push_localized("", &status, &status, "", "", "info", String::new());
    } else if !updates.is_empty() {
        let locale = i18n::current_bcp47();
        let names_en: Vec<&str> = updates.iter().map(|e| e.name.as_str()).collect();
        let names_loc: Vec<&str> = updates.iter().map(|e| e.display_name(locale)).collect();
        let en = format!("Updates available: {}", names_en.join(", "));
        let loc = i18n::tr1("Updates available: {}", names_loc.join(", "));
        r.push_localized("", &en, &loc, "", "", "info", String::new());
    }
    if tab_key == "browse" {
        browse(r);
    } else {
        installed(r, &updates);
    }
}

/// Settings → Extensions: plugins live in the Extensions window now; this page links
/// to it and keeps the global options.
pub(crate) fn extensions_page(r: &mut Rows) {
    r.cat("Extensions").section(
        i18n::tr_mark("Plugins"),
        i18n::tr_mark("Each plugin has a tab in the Extensions window (Ctrl+E) with its actions and settings."),
        &[("ext.window", i18n::tr("Open Extensions"))],
    );
    let auto =
        r.c.plugins
            .get(plugins::packages::GLOBAL_ID)
            .and_then(|s| s.settings.get("autocheck"))
            .is_none_or(|v| v == "true");
    r.toggle(
        "ext.autocheck",
        i18n::tr_mark("Check for plugin updates daily"),
        i18n::tr_mark("Download the plugin catalog at most once a day when Vivi starts. Nothing else is sent."),
        auto,
    );
    r.toggle(
        &format!("ext.{}", crate::notify::KEY),
        i18n::tr_mark("Desktop notifications from extensions"),
        i18n::tr_mark("Plugins that can notify (for example when a download finishes) show a system notification. Off: the message shows in the player instead."),
        crate::notify::enabled(r.c),
    );
    let startup = plugins::scripts::load_on_startup(r.c);
    r.toggle(
        "scripts.startup",
        i18n::tr_mark("Load add-ons on startup"),
        i18n::tr_mark("Load enabled mpv scripts and downloaded plugins when Vivi starts."),
        startup,
    )
    .section(
        i18n::tr_mark("mpv scripts"),
        &config::scripts_dir().display().to_string(),
        &[
            ("scripts.folder", i18n::tr("Open folder")),
            ("scripts.rescan", i18n::tr("Rescan")),
        ],
    );
}

pub(crate) fn plugin_setting_rows(r: &mut Rows, m: &plugins::Manifest) {
    use plugins::SettingKind;
    for st in &m.settings {
        let id = plugins::setting_id(&m.id, &st.key);
        let val = plugins::setting_value(r.c, m, &st.key);
        let title_loc = m.display_setting_title(st);
        let info_loc = m.display_setting_info(st);
        match &st.kind {
            SettingKind::Toggle => {
                r.push_localized(
                    &id,
                    &st.title,
                    &title_loc,
                    &st.info,
                    &info_loc,
                    "toggle",
                    (val == "true").to_string(),
                );
            }
            SettingKind::Choice(o) => {
                let keys: Vec<&str> = o.iter().map(String::as_str).collect();
                let labels_owned: Vec<std::borrow::Cow<'_, str>> = o
                    .iter()
                    .map(|opt| m.display_setting_option(st, opt))
                    .collect();
                let labels: Vec<&str> = labels_owned.iter().map(AsRef::as_ref).collect();
                r.push_localized(
                    &id, &st.title, &title_loc, &st.info, &info_loc, "choice", val,
                );
                r.last().options = strs(&keys);
                r.last().labels = strs(&labels);
            }
            SettingKind::Text(_) => {
                let ph = m.display_setting_placeholder(st);
                r.push_localized(&id, &st.title, &title_loc, &st.info, &info_loc, "text", val);
                r.last().options = strs(&[ph.as_ref()]);
            }
            SettingKind::Secret => {
                r.push_localized(
                    &id, &st.title, &title_loc, &st.info, &info_loc, "secret", val,
                );
                r.last().options = strs(&[""]);
            }
            SettingKind::Action(_) => {
                let label = m.display_setting_action_label(st);
                r.push_localized(
                    &id,
                    &st.title,
                    &title_loc,
                    &st.info,
                    &info_loc,
                    "action",
                    label.into_owned(),
                );
            }
        }
    }
}

pub(crate) fn plugin_rows(
    r: &mut Rows,
    m: &plugins::Manifest,
    src: &str,
    after: impl FnOnce(&mut Rows),
) {
    let on = plugins::is_enabled(r.c, m);
    let name_loc = m.display_name();
    let desc_loc = m.display_description();
    r.push_localized(
        &plugins::toggle_id(&m.id),
        &m.name,
        &name_loc,
        &m.description,
        &desc_loc,
        "plugin",
        on.to_string(),
    );
    r.last().options = strs(&[&m.version, &m.author, &m.icon, src]);
    after(r);
    if !on {
        return;
    }
    plugin_setting_rows(r, m);
}

pub(crate) fn installed(r: &mut Rows, updates: &[plugins::packages::Entry]) {
    use plugins::{packages, Origin};
    let all = plugins::manifests();
    let pk = packages::installed(&packages::root());
    let busy = packages::with_state(|s| s.busy.clone());
    r.header(i18n::tr_mark("Built-in"));
    for m in all.iter().filter(|m| m.origin == Origin::Builtin) {
        plugin_rows(r, m, i18n::tr("Built-in"), |r| {
            // Live state a plugin reports (e.g. YouTube Music: who is signed in).
            if let Some(s) = plugins::query::<String>(&m.id, "status") {
                if plugins::is_enabled(r.c, m) {
                    r.push_localized("", &s, &s, "", "", "info", String::new());
                }
            }
        });
    }
    r.header(i18n::tr_mark("Downloaded"));
    if pk.is_empty() {
        r.push(
            "",
            i18n::tr_mark("No downloaded plugins yet. Open Browse to install some."),
            "",
            "info",
            String::new(),
        );
    }
    for m in all.iter().filter(|m| m.origin == Origin::Package) {
        let Some(p) = pk.iter().find(|p| p.manifest.id == m.id) else {
            continue;
        };
        let up = updates.iter().find(|e| e.id == m.id);
        plugin_rows(r, m, i18n::tr("Downloaded"), |r| {
            let mut title_en = format!("Version {}", p.manifest.version);
            let mut title_loc = i18n::tr1("Version {}", &p.manifest.version);
            if let Some(st) = plugins::script_status(&m.id) {
                let st_en = plugins::script_status_en(&m.id).unwrap_or_else(|| st.clone());
                title_en += &format!("  ·  {st_en}");
                title_loc += &format!("  ·  {st}");
            }
            let mut actions = Vec::new();
            let mut labels = Vec::new();
            if let Some(u) = up {
                title_en += &format!("  ·  {} available", u.version);
                title_loc += &format!("  ·  {}", i18n::tr1("{} available", &u.version));
                actions.push("update");
                labels.push(i18n::tr("Update"));
            }
            if let Some(prev) = p.previous.first() {
                title_en += &format!("  ·  previous {prev}");
                title_loc += &format!("  ·  {}", i18n::tr1("previous {}", prev));
                actions.push("rollback");
                labels.push(i18n::tr("Roll back"));
            }
            actions.push("uninstall");
            labels.push(i18n::tr("Uninstall"));
            let perms_en = packages::describe_permissions_en(&p.manifest.permissions);
            let perms_loc = packages::describe_permissions(&p.manifest.permissions);
            r.push_localized(
                &format!("pkg.{}", m.id),
                &title_en,
                &title_loc,
                &perms_en,
                &perms_loc,
                "buttons",
                String::new(),
            );
            let row = r.last();
            row.actions = strs(&actions);
            row.labels = strs(&labels);
            row.enabled = busy.is_none();
        });
    }
    r.header(i18n::tr_mark("mpv Scripts"));
    let scripts: Vec<_> = all.iter().filter(|m| m.origin == Origin::Script).collect();
    if scripts.is_empty() {
        let dir = config::scripts_dir().display().to_string();
        let en = format!("No scripts yet. Put mpv .lua or .js scripts in {dir} and press Rescan.");
        let loc = i18n::tr1(
            "No scripts yet. Put mpv .lua or .js scripts in {} and press Rescan.",
            dir,
        );
        r.push_localized("", &en, &loc, "", "", "info", String::new());
    }
    for m in scripts {
        plugin_rows(r, m, i18n::tr("mpv script"), |r| {
            if let Some(st) = plugins::script_status(&m.id) {
                let st_en = plugins::script_status_en(&m.id).unwrap_or_else(|| st.clone());
                r.push_localized("", &st_en, &st, "", "", "info", String::new());
            }
        });
    }
    let startup = plugins::scripts::load_on_startup(r.c);
    r.toggle(
        "scripts.startup",
        i18n::tr_mark("Load add-ons on startup"),
        i18n::tr_mark("Load enabled mpv scripts and downloaded plugins when Vivi starts."),
        startup,
    )
    .action(
        "scripts.folder",
        i18n::tr_mark("Scripts folder"),
        &config::scripts_dir().display().to_string(),
        i18n::tr("Open"),
    )
    .action(
        "scripts.rescan",
        i18n::tr_mark("Rescan scripts"),
        i18n::tr_mark("Pick up scripts added since Vivi started."),
        i18n::tr("Rescan"),
    );
}

/// Catalog tab.
pub(crate) fn browse(r: &mut Rows) {
    use plugins::packages::{self, cmp_version, compatible, describe_permissions};
    let (catalog, fetched, fetching, busy, confirm) = packages::with_state(|s| {
        (
            s.catalog.clone(),
            s.fetched,
            s.fetching,
            s.busy.clone(),
            s.confirm.clone(),
        )
    });
    let inst = packages::installed(&packages::root());
    let when = fetched
        .and_then(|t| t.elapsed().ok())
        .map(|e| match e.as_secs() {
            s if s < 120 => ("just now".to_string(), i18n::tr("just now").to_string()),
            s if s < 7200 => (
                format!("{} min ago", s / 60),
                i18n::tr1("{} min ago", s / 60),
            ),
            s if s < 172_800 => (
                format!("{} h ago", s / 3600),
                i18n::tr1("{} h ago", s / 3600),
            ),
            s => (
                format!("{} days ago", s / 86400),
                i18n::tr_n("{n} day ago", "{n} days ago", s / 86400),
            ),
        });
    let (when_en, when_loc) = when
        .as_ref()
        .map_or(("never", i18n::tr("never")), |(en, loc)| {
            (en.as_str(), loc.as_str())
        });
    let url = packages::index_url();
    let check_info_en = format!("Catalog: {url}. Last checked {when_en}.");
    let check_info_loc = i18n::tr_fmt(
        "Catalog: {url}. Last checked {when}.",
        &[("url", &url), ("when", &when_loc)],
    );
    r.header(i18n::tr_mark("Plugin catalog"))
        .push_localized(
            "ext.check",
            i18n::tr_mark("Check for updates"),
            i18n::tr("Check for updates"),
            &check_info_en,
            &check_info_loc,
            "action",
            if fetching {
                i18n::tr("Checking…")
            } else {
                i18n::tr("Check now")
            }
            .into(),
        )
        .enabled(!fetching);
    let auto =
        r.c.plugins
            .get(packages::GLOBAL_ID)
            .and_then(|s| s.settings.get("autocheck"))
            .is_none_or(|v| v == "true");
    r.toggle(
        "ext.autocheck",
        i18n::tr_mark("Check for plugin updates daily"),
        i18n::tr_mark("Download the plugin catalog at most once a day when Vivi starts. Nothing else is sent."),
        auto,
    );
    if catalog.is_empty() {
        r.push(
            "",
            if fetching {
                i18n::tr_mark("Loading the catalog…")
            } else {
                i18n::tr_mark("The catalog has not been downloaded yet. Press Check now.")
            },
            "",
            "info",
            String::new(),
        );
    }
    r.header(i18n::tr_mark("Available plugins"));
    // Recommended plugins (catalog featured_rank, else packages::RECOMMENDED) on top, by rank.
    for e in packages::browse_order(&catalog) {
        let have = inst.iter().find(|i| i.manifest.id == e.id);
        // Deprecated plugins are only listed while installed (to uninstall them).
        if e.deprecated.is_some() && have.is_none() {
            continue;
        }
        let (state, actions, labels): (String, Vec<&str>, Vec<&str>) = if busy.as_deref()
            == Some(&e.id)
        {
            (i18n::tr("Downloading…").into(), vec![], vec![])
        } else if confirm.as_deref() == Some(&e.id) {
            (
                i18n::tr1(
                    "{}. Plugins run as mpv scripts with your user's rights; install only ones you trust.",
                    describe_permissions(&e.permissions),
                ),
                vec!["allow", "cancel"],
                vec![i18n::tr("Allow & install"), i18n::tr("Cancel")],
            )
        } else if !compatible(&e.min_vivi) {
            (
                i18n::tr1("Needs Vivi {} or newer", &e.min_vivi),
                vec![],
                vec![],
            )
        } else if !e.available() && have.is_none() {
            (
                i18n::tr1("Not available for {} yet", packages::platform()),
                vec![],
                vec![],
            )
        } else {
            match have {
                Some(h) if cmp_version(&e.version, &h.manifest.version).is_gt() => (
                    i18n::tr1("Installed {} · update available", &h.manifest.version),
                    vec!["update", "uninstall"],
                    vec![i18n::tr("Update"), i18n::tr("Uninstall")],
                ),
                Some(h) => (
                    i18n::tr1("Installed {}", &h.manifest.version),
                    vec!["uninstall"],
                    vec![i18n::tr("Uninstall")],
                ),
                None => (String::new(), vec!["install"], vec![i18n::tr("Install")]),
            }
        };
        // Pending update: show "What's new" from the catalog changelog instead of the description.
        let news = have
            .filter(|h| cmp_version(&e.version, &h.manifest.version).is_gt())
            .map(|h| e.whats_new(&h.manifest.version))
            .filter(|n| !n.is_empty());
        let locale = i18n::current_bcp47();
        let (info_en, info_loc) = match &e.deprecated {
            Some(d) => {
                let text_en = d.text_en(&e.name);
                let text_loc = e.display_deprecated_text(locale);
                (
                    format!("Deprecated: {text_en}"),
                    i18n::tr1("Deprecated: {}", text_loc),
                )
            }
            None => match news {
                Some(n) => (format!("What's new: {n}"), i18n::tr1("What's new: {}", n)),
                None => (
                    e.description.clone(),
                    e.display_description(locale).to_string(),
                ),
            },
        };
        r.push_localized(
            &format!("pkg.{}", e.id),
            &e.name,
            e.display_name(locale),
            &info_en,
            &info_loc,
            "package",
            if confirm.as_deref() == Some(&e.id) {
                "confirm".into()
            } else {
                String::new()
            },
        );
        let mut size = packages::human_size(e.download_size());
        let size_note = e.display_size_note(locale);
        if !size_note.is_empty() {
            size = format!("{size} {size_note}");
        }
        let perms = describe_permissions(&e.permissions);
        let rec = if packages::recommended_rank(&catalog, e).is_some() {
            i18n::tr("Recommended")
        } else {
            ""
        };
        r.last().options = strs(&[&e.version, &e.author, &e.icon, &perms, &state, &size, rec]);
        r.last().labels = strs(&labels);
        r.last().actions = strs(&actions);
        r.last().enabled = busy.is_none();
    }
    r.action(
        "scripts.catalog",
        i18n::tr_mark("Plugin catalog on the web"),
        CATALOG_URL,
        i18n::tr("Open catalog"),
    );
}

pub(crate) fn open_url(u: &str) {
    #[cfg(target_os = "windows")]
    let r = crate::util::command("explorer").arg(u).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(u).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(u).spawn();
    if let Err(e) = r {
        eprintln!("vivi: open {u}: {e}");
    }
}
