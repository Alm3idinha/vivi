//! Extensions window and the sidebar's Sources (ui/extensions.slint,
//! ui/state/extensions.slint).
//!
//! The window has a vertical tab per plugin plus All / Marketplace. A plugin tab shows
//! its overview (description, status, where it shows up from its contribution points,
//! its action buttons, Open for sources); the gear switches to its settings, plus
//! "Show in sidebar" / order for sources and "Show on Home" / order for Home widgets. Row changes go through
//! `Settings.setting-changed`, so the window and Settings share one handler.

use crate::config::Config;
use crate::i18n;
use crate::plugins::{self, contrib, Manifest, Origin, SettingKind};
use crate::settings::{self, Rows};
use crate::{AppWindow, ExtAction, ExtTab, ExtWidget, SettingRow};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

struct State {
    app: slint::Weak<AppWindow>,
    cfg: crate::app::state::AppState,
    rows: Rc<VecModel<SettingRow>>,
}

thread_local! {
    static ST: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub fn setup(app: &AppWindow, cfg: crate::app::state::AppState) {
    let rows: Rc<VecModel<SettingRow>> = Rc::new(VecModel::default());
    let g = app.global::<crate::Extensions>();
    g.set_rows(ModelRc::from(rows.clone()));
    ST.with(|s| {
        *s.borrow_mut() = Some(State {
            app: app.as_weak(),
            cfg,
            rows,
        })
    });
    let w = app.as_weak();
    g.on_select(move |tab, gear| {
        if let Some(a) = w.upgrade() {
            open(&a, &tab, gear);
        }
    });
    g.on_run(|id, cmd| {
        let cmd = if cmd == "::source" {
            source_command(&id)
        } else {
            cmd.to_string()
        };
        // A Home tile or list row: "<command>\n<item id>" sends the item id as argument.
        match cmd.split_once('\n') {
            Some((c, item)) => plugins::run(&id, c, &[item.to_string()]),
            None => plugins::run(&id, &cmd, &[]),
        };
    });
    let w = app.as_weak();
    g.on_open_replacement(move |r| {
        if let Some(a) = w.upgrade() {
            plugins::packages::open_replacement(&a, &r);
        }
    });
    let w = app.as_weak();
    g.on_uninstall(move || {
        if let Some(a) = w.upgrade() {
            uninstall(&a);
        }
    });
    let w = app.as_weak();
    g.on_open_browser(move || {
        let Some(a) = w.upgrade() else { return };
        let id = a.global::<crate::Extensions>().get_tab().to_string();
        let cmd = source_command(&id);
        if !cmd.is_empty() {
            a.global::<crate::Overlays>().set_extensions_open(false);
            plugins::run(&id, &cmd, &[]);
        }
    });
}

/// Command of plugin `id`'s `sidebar.source` entry ("" opens its tab).
fn source_command(id: &str) -> String {
    plugins::contributions_all(contrib::SIDEBAR_SOURCE)
        .into_iter()
        .find(|e| e.id == id)
        .map(|e| e.command)
        .unwrap_or_default()
}

/// "Uninstall…" on a package's page: ask (with "Keep its data"), uninstall, then go back
/// to the plugin list.
pub(crate) fn uninstall(a: &AppWindow) {
    let id = a.global::<crate::Extensions>().get_tab().to_string();
    if plugins::manifests()
        .iter()
        .any(|m| m.id == id && m.origin == Origin::Package)
    {
        confirm_uninstall(a, &id, true);
    }
}

/// Ask before uninstalling downloaded plugin `id` (#96), from its page or from Settings →
/// Extensions: "Keep its data" (unchecked) leaves its settings and data folder. Sidebar
/// icons, chips and menus follow through [`refresh`]; `back` returns the Extensions window
/// to the plugin list.
pub(crate) fn confirm_uninstall(a: &AppWindow, id: &str, back: bool) {
    let name = plugins::manifests()
        .into_iter()
        .find(|m| m.id == id)
        .map(|m| m.display_name().into_owned())
        .or_else(|| {
            let locale = i18n::current_bcp47();
            plugins::packages::with_state(|s| {
                s.catalog
                    .iter()
                    .find(|e| e.id == id)
                    .map(|e| e.display_name(locale).to_string())
            })
        })
        .unwrap_or_else(|| id.to_string());
    let id = id.to_string();
    let w = a.as_weak();
    crate::dialogs::confirm_core_check(
        a,
        "uninstall-plugin",
        i18n::tr("Uninstall"),
        &i18n::tr1("Uninstall {}?", &name),
        i18n::tr("Its settings and downloaded data are removed."),
        i18n::tr("Uninstall"),
        (
            i18n::tr("Keep its data"),
            i18n::tr("Its settings and downloaded data stay, ready if you install it again."),
        ),
        move |keep| {
            let res = plugins::packages::remove(&id, keep);
            let Some(a) = w.upgrade() else { return };
            if back {
                let g = a.global::<crate::Extensions>();
                g.set_tab("".into());
                g.set_gear(false);
            }
            settings::refresh_ui();
            plugins::packages::toast(&match res {
                Ok(()) => i18n::tr1(
                    "Uninstalled {}. If it is running, it stops when Vivi restarts",
                    &name,
                ),
                Err(e) => i18n::tr_fmt(
                    "Could not uninstall {name}: {error}",
                    &[("name", &name), ("error", &e)],
                ),
            });
        },
    );
}

/// Open the window on `tab` (a plugin id, "" = All / Marketplace), on its settings
/// when `gear`.
pub fn open(a: &AppWindow, tab: &str, gear: bool) {
    let g = a.global::<crate::Extensions>();
    g.set_tab(tab.into());
    g.set_gear(gear && !tab.is_empty());
    a.global::<crate::Overlays>().set_settings_open(false);
    a.global::<crate::Overlays>().set_extensions_open(true);
    refresh();
}

/// Toggle the window (Ctrl+E).
pub fn toggle(a: &AppWindow) {
    if a.global::<crate::Overlays>().get_extensions_open() {
        a.global::<crate::Overlays>().set_extensions_open(false);
    } else {
        let tab = a.global::<crate::Extensions>().get_tab();
        open(a, &tab, false);
    }
}

fn tab_of(m: &Manifest, c: &Config) -> ExtTab {
    ExtTab {
        id: m.id.as_str().into(),
        name: m.display_name().as_ref().into(),
        icon: m.icon.as_str().into(),
        on: plugins::is_enabled(c, m),
        source: m.role == contrib::Role::Source,
    }
}

/// "Where it shows up" lines of a manifest (entries that moved to an enabled plugin left
/// out, as the menus and palette leave them out; see `contrib::MOVED`).
pub fn places(m: &Manifest) -> Vec<String> {
    let mut v: Vec<String> = m
        .contributes
        .iter()
        .filter(|c| !moved_away(&m.id, c))
        .map(|c| {
            let at = contrib::describe_localized(&c.point);
            let line = if c.label.is_empty() || c.label == m.name {
                at.into_owned()
            } else {
                let label = m.display_contribution_label(c);
                i18n::tr_fmt("{point}: {label}", &[("point", &at), ("label", &label)])
            };
            // Player-menu conditions (#93): "… (streams, YouTube)".
            let when = c.conditions();
            if when.is_empty() {
                line
            } else {
                let desc = when.display_describe();
                i18n::tr_fmt("{line} ({when})", &[("line", &line), ("when", &desc)])
            }
        })
        .collect();
    v.dedup();
    v
}

/// Entry `c` of plugin `id` moved to another plugin that offers it at the same point now.
fn moved_away(id: &str, c: &contrib::Contribution) -> bool {
    contrib::MOVED.iter().any(|(oid, ocmd, nid, ncmd)| {
        id == *oid
            && c.command == *ocmd
            && plugins::contributions_all(&c.point)
                .iter()
                .any(|e| e.id == *nid && e.command == *ncmd)
    })
}

/// Rows of the gear view: the plugin's settings, then sidebar options for sources.
pub(crate) fn gear_rows(r: &mut Rows, m: &Manifest) {
    r.cat("Extensions");
    settings::plugin_setting_rows(r, m);
    if m.role == contrib::Role::Source {
        r.header(i18n::tr_mark("Sidebar"));
        r.toggle(
            &format!("src.{}.show", m.id),
            i18n::tr_mark("Show in Sources"),
            i18n::tr_mark("List this plugin under Sources in the sidebar and on Home."),
            !plugins::source_hidden(r.c, &m.id),
        );
        r.buttons_with_actions(
            &format!("src.{}", m.id),
            i18n::tr_mark("Position in Sources"),
            "",
            &["up", "down"],
            &[i18n::tr("Move up"), i18n::tr("Move down")],
        );
    }
    if m.contributes
        .iter()
        .any(|c| c.point == contrib::HOME_WIDGET)
    {
        r.header(i18n::tr_mark("Home"));
        r.toggle(
            &format!("src.{}.home-show", m.id),
            i18n::tr_mark("Show on Home"),
            i18n::tr_mark("Show this plugin's widgets on the Home screen."),
            crate::homeview::plugin_on(&m.id),
        );
        r.buttons_with_actions(
            &format!("src.{}.home", m.id),
            i18n::tr_mark("Position on Home"),
            "",
            &["up", "down"],
            &[i18n::tr("Move up"), i18n::tr("Move down")],
        );
    }
}

/// A `src.<id>[.show|.home|.home-show]` row changed (from `Settings.setting-changed`).
pub fn source_setting(rest: &str, value: &str) {
    let show = if value == "true" { "show" } else { "hide" };
    let mv = if value == "up" || value == "Move up" {
        "up"
    } else {
        "down"
    };
    if let Some(id) = rest.strip_suffix(".home-show") {
        crate::homeview::plugin_arrange(id, show);
    } else if let Some(id) = rest.strip_suffix(".home") {
        crate::homeview::plugin_arrange(id, mv);
    } else if let Some(id) = rest.strip_suffix(".show") {
        plugins::arrange_source(id, show);
    } else {
        plugins::arrange_source(rest, mv);
    }
}

/// Home widgets of the enabled plugins: the static manifest text, or the live content a
/// package sent (`vivi-content <id> home`, see `plugins::content`).
fn widgets(all: &[Manifest]) -> Vec<ExtWidget> {
    use plugins::content::{self, Surface, HOME_ROWS};
    plugins::contributions(contrib::HOME_WIDGET)
        .into_iter()
        .map(|e| {
            let info = all
                .iter()
                .find(|m| m.id == e.id)
                .map(|m| m.display_description().into_owned())
                .unwrap_or_default();
            let live = content::get(&e.id, Surface::Home);
            let c = live.clone().unwrap_or_default();
            ExtWidget {
                live: live.is_some(),
                info: if c.sub.is_empty() || live.is_none() {
                    info.as_str()
                } else {
                    c.sub.as_str()
                }
                .into(),
                label: if c.title.is_empty() {
                    e.display_label().as_ref().into()
                } else {
                    c.title.as_str().into()
                },
                value: c.value.as_str().into(),
                progress: c.progress.unwrap_or(-1.0),
                rows: ModelRc::new(VecModel::from(c.ui_rows(HOME_ROWS))),
                name: e.display_name().as_ref().into(),
                id: e.id.into(),
                icon: e.icon.into(),
                command: e.command.into(),
            }
        })
        .collect()
}

/// A package changed its Home widget content: rebuild only the widgets.
pub fn refresh_widgets() {
    let Some(a) = ST.with(|s| s.borrow().as_ref().and_then(|s| s.app.upgrade())) else {
        return;
    };
    let all = plugins::manifests();
    a.global::<crate::Extensions>()
        .set_widgets(ModelRc::new(VecModel::from(widgets(&all))));
    crate::homeview::repack();
}

/// Rebuild tabs, sidebar sources and the selected tab (after any plugin change).
pub fn refresh() {
    let Some((a, cfg, rows)) = ST.with(|s| {
        let s = s.borrow();
        let s = s.as_ref()?;
        Some((s.app.upgrade()?, s.cfg.clone(), s.rows.clone()))
    }) else {
        return;
    };
    let c = cfg.config();
    let g = a.global::<crate::Extensions>();
    let mut all = plugins::manifests();
    // Sources first (the window lists them in their own group), then features.
    all.sort_by_key(|m| m.role != contrib::Role::Source);
    let tabs: Vec<ExtTab> = all.iter().map(|m| tab_of(m, &c)).collect();
    g.set_tabs(ModelRc::new(VecModel::from(tabs)));
    let sources: Vec<ExtTab> = plugins::contributions(contrib::SIDEBAR_SOURCE)
        .into_iter()
        .map(|e| ExtTab {
            name: e.display_label().as_ref().into(),
            id: e.id.into(),
            icon: e.icon.into(),
            on: true,
            source: true,
        })
        .collect();
    g.set_sources(ModelRc::new(VecModel::from(sources)));
    g.set_widgets(ModelRc::new(VecModel::from(widgets(&all))));
    // Plugin buttons in the bottom bar follow the plugins being turned on / off.
    settings::apply_toolbar(&a, &c);
    if !a.global::<crate::Overlays>().get_extensions_open() {
        return;
    }
    let tab = g.get_tab().to_string();
    g.set_index(
        all.iter()
            .position(|m| m.id == tab)
            .map_or(-1, |i| i as i32),
    );
    let mut r = Rows::new(&c, "Extensions");
    match all.iter().find(|m| m.id == tab) {
        None => {
            g.set_tab("".into());
            g.set_gear(false);
            settings::extensions(&mut r);
        }
        Some(m) => {
            let src = match m.origin {
                Origin::Builtin => i18n::tr("Built-in"),
                Origin::Package => i18n::tr("Downloaded"),
                Origin::Script => i18n::tr("mpv script"),
            };
            let mut meta = Vec::new();
            if !m.version.is_empty() {
                meta.push(format!("v{}", m.version));
            }
            if !m.author.is_empty() {
                meta.push(m.author.clone());
            }
            meta.push(src.to_string());
            meta.push(if m.role == contrib::Role::Source {
                i18n::tr("Source").into()
            } else {
                i18n::tr("Feature").into()
            });
            g.set_title(m.display_name().as_ref().into());
            g.set_info(m.display_description().as_ref().into());
            g.set_meta(meta.join("  ·  ").into());
            g.set_icon(m.icon.as_str().into());
            g.set_on(plugins::is_enabled(&c, m));
            g.set_removable(m.origin == Origin::Package);
            g.set_source(m.role == contrib::Role::Source && !source_command(&m.id).is_empty());
            // Packages report through script messages; built-ins answer a "status" query
            // (e.g. who is signed in).
            let status = plugins::script_status(&m.id).or_else(|| {
                (m.origin == Origin::Builtin && plugins::is_enabled(&c, m))
                    .then(|| plugins::query::<String>(&m.id, "status"))
                    .flatten()
            });
            g.set_status(status.unwrap_or_default().into());
            let dep_entry = (m.origin == Origin::Package)
                .then(|| plugins::packages::deprecated_entry(&m.id))
                .flatten();
            let locale = i18n::current_bcp47();
            g.set_deprecated(
                dep_entry
                    .as_ref()
                    .map(|e| e.display_deprecated_text(locale))
                    .unwrap_or_default()
                    .into(),
            );
            let label = dep_entry
                .as_ref()
                .and_then(|e| {
                    e.deprecated.as_ref().filter(|d| d.can_open()).map(|_| {
                        let a = e.display_deprecated_action(locale);
                        if a.is_empty() {
                            i18n::tr("Open").to_string()
                        } else {
                            a.to_string()
                        }
                    })
                })
                .unwrap_or_default();
            g.set_replacement_label(label.into());
            g.set_replacement(
                dep_entry
                    .and_then(|e| e.deprecated.map(|d| d.replacement))
                    .unwrap_or_default()
                    .into(),
            );
            let mut p = places(m);
            p.push(i18n::tr("Extensions window").into());
            g.set_places(crate::util::strings(p.iter().map(String::as_str)));
            let actions: Vec<ExtAction> = m
                .settings
                .iter()
                .filter_map(|s| match &s.kind {
                    SettingKind::Action(_) => Some(ExtAction {
                        id: plugins::setting_id(&m.id, &s.key).into(),
                        title: m.display_setting_title(s).as_ref().into(),
                        label: m.display_setting_action_label(s).as_ref().into(),
                    }),
                    _ => None,
                })
                .collect();
            g.set_actions(ModelRc::new(VecModel::from(actions)));
            g.set_has_settings(
                m.role == contrib::Role::Source
                    || m.settings
                        .iter()
                        .any(|s| !matches!(s.kind, SettingKind::Action(_))),
            );
            if g.get_gear() {
                gear_rows(&mut r, m);
            }
        }
    }
    let new: Vec<SettingRow> = r.v.into_iter().map(|(row, _)| row).collect();
    // Same rows: update values in place so a focused text field keeps its focus.
    let same = new.len() == rows.row_count()
        && new
            .iter()
            .zip(rows.iter())
            .all(|(a, b)| a.id == b.id && a.title == b.title && a.kind == b.kind);
    if same {
        for (i, r) in new.into_iter().enumerate() {
            if rows
                .row_data(i)
                .is_some_and(|o| settings::row_changed(&o, &r))
            {
                rows.set_row_data(i, r);
            }
        }
    } else {
        rows.set_vec(new);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_describe_contributions() {
        let m = Manifest::builtin("x", "X", "", "plugins")
            .source("open")
            .contribute(contrib::MENU_SUBTITLES, "Search online…", "open");
        assert_eq!(
            places(&m),
            ["Sidebar → Sources", "Subtitles menu: Search online…"]
        );
    }
}
