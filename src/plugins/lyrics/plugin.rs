//! The Lyrics plugin: hooks the host calls (manifest, settings, ticks, commands).

use super::*;

impl Plugin for Lyrics {
    fn manifest(&self) -> Manifest {
        Manifest::builtin(
            ID,
            i18n::tr_mark("Lyrics"),
            i18n::tr_mark("Synced lyrics as a karaoke overlay, a full-screen karaoke view with word highlight or a side-drawer list, from your pick, a .lrc file, the file's tags or LRCLIB; click a line to jump there, per-track timing offset, save as .lrc or embed, radio lyrics by stream title, instrumental tracks recognised."),
            "lyrics",
        )
        .contribute(contrib::PALETTE_COMMAND, i18n::tr_mark("Find lyrics"), "search-open")
        .contribute(contrib::PALETTE_COMMAND, i18n::tr_mark("Karaoke lyrics view"), "karaoke")
        .contribute(contrib::CONTROLBAR_BUTTON, i18n::tr_mark("Karaoke lyrics view"), "karaoke")
        .contribute(contrib::CONTEXT_PLAYER, i18n::tr_mark("Find lyrics…"), "search-open")
        .when(&["audio"])
        .contribute(contrib::DRAWER_PANEL, i18n::tr_mark("Lyrics"), "")
        .setting(SettingSpec::toggle(
            "online",
            i18n::tr_mark("Search lyrics online (LRCLIB)"),
            i18n::tr_mark("Sends artist, title, album and duration to lrclib.net (radio: the stream title). Results are cached; songs not found are asked again after a week."),
            true,
        ))
        .setting(SettingSpec::choice(
            "save-mode",
            i18n::tr_mark("Keep downloaded lyrics"),
            i18n::tr_mark("Also store lyrics found on LRCLIB with the song: a .lrc file next to it (never replaces one) or embedded in its tags (a tag backup is kept, Auto-tagger → Restore)."),
            &[
                i18n::tr_mark("Don't save"),
                i18n::tr_mark("Save .lrc next to the song"),
                i18n::tr_mark("Embed in the file's tags"),
            ],
        ))
        .setting(SettingSpec::choice(
            "radio-mode",
            i18n::tr_mark("Radio lyrics"),
            i18n::tr_mark("Network streams: lyrics are looked up when the stream title changes. The song's start is unknown, so they start as a list; with synced lyrics, click the line being sung to sync them."),
            &[
                i18n::tr_mark("Click a line to sync"),
                i18n::tr_mark("Plain lyrics"),
                i18n::tr_mark("Off"),
            ],
        ))
        .setting(SettingSpec::choice(
            "size",
            i18n::tr_mark("Text size"),
            "",
            &[
                i18n::tr_mark("Medium"),
                i18n::tr_mark("Small"),
                i18n::tr_mark("Large"),
            ],
        ))
        .setting(SettingSpec::choice(
            "display",
            i18n::tr_mark("Lyrics display"),
            i18n::tr_mark("Off hides lyrics, Text is the overlay on the player, Karaoke is the full-screen view. L cycles the three."),
            &[
                i18n::tr_mark("Text"),
                i18n::tr_mark("Off"),
                i18n::tr_mark("Karaoke"),
            ],
        ))
        .setting(SettingSpec::action(
            "clear-cache",
            i18n::tr_mark("Downloaded lyrics"),
            i18n::tr_mark("Delete cached lyrics, including songs remembered as not found and your manual picks."),
            i18n::tr_mark("Clear cache"),
        ))
    }
    fn enable(&mut self, cx: &Ctx) {
        cx.app.global::<crate::Lyrics>().set_enabled(true);
        // Side drawer lines (a click seeks there).
        cx.app
            .global::<crate::Lyrics>()
            .on_cmd(|n, a| crate::plugins::command(ID, &n, &[a.to_string()]));
        self.apply_size(cx);
        self.apply_display(cx, false);
        if cx.app.global::<crate::Playback>().get_has_media() {
            self.load(cx);
        }
    }
    fn disable(&mut self, cx: &Ctx) {
        cx.app.global::<crate::Lyrics>().set_enabled(false);
        cx.app.global::<crate::Overlays>().set_karaoke_open(false);
        cx.app.global::<crate::Overlays>().set_ls_open(false);
        self.task.cancel();
        self.show(cx, None);
    }
    fn file_loaded(&mut self, cx: &Ctx) {
        self.load(cx);
        self.apply_display(cx, false);
    }
    fn setting_changed(&mut self, cx: &Ctx, key: &str) {
        match key {
            "size" => self.apply_size(cx),
            "display" => self.apply_display(cx, false),
            "online" | "radio-mode" => self.load(cx),
            _ => {}
        }
    }
    fn locale_changed(&mut self, cx: &Ctx) {
        self.update_info(cx);
    }
    fn command(&mut self, cx: &Ctx, name: &str, args: &[String]) {
        let arg = args.first().map(String::as_str).unwrap_or("");
        let idx = arg.parse::<usize>().ok();
        match name {
            "clear-cache" => {
                let _ = std::fs::remove_dir_all(lyrics_dir());
                cx.toast(i18n::tr("Lyrics cache cleared"));
                self.load(cx);
            }
            "display" => {
                let mode = match arg {
                    "Off" | "Text" | "Karaoke" => arg,
                    "next" | "cycle" | "" => next_display(&cx.get("display")),
                    _ => return,
                };
                self.set_display(cx, mode, true);
            }
            "karaoke" => {
                // Bar / Esc / MCP: open karaoke, or leave it for the Text overlay.
                let on = match arg {
                    "on" => true,
                    "off" => false,
                    _ => !cx.app.global::<crate::Overlays>().get_karaoke_open(),
                };
                self.set_display(cx, if on { "Karaoke" } else { "Text" }, false);
            }
            "offset" => match arg {
                "reset" => self.set_offset(cx, 0.0),
                d => {
                    if let Ok(d) = d.parse::<f64>() {
                        self.set_offset(cx, self.offset + d);
                    }
                }
            },
            "sync-line" => {
                if let Some(i) = idx {
                    self.sync_line(cx, i);
                }
            }
            "seek-line" => {
                if let Some(i) = idx {
                    self.seek_line(cx, i);
                }
            }
            "search-open" => self.search_open(cx),
            "search" => self.search_run(cx),
            "search-select" => {
                if let Some(i) = idx {
                    self.search_select(cx, i);
                }
            }
            "search-use" | "search-plain" => {
                if let Some(i) = idx {
                    self.search_use(cx, i, name == "search-plain");
                }
            }
            "search-close" => {
                self.search.task.cancel();
                cx.app.global::<crate::Lyrics>().set_search_busy(false);
                cx.app.global::<crate::Overlays>().set_ls_open(false);
            }
            "forget" => {
                let _ = std::fs::remove_file(manual_file(&self.key));
                if let Some(r) = self.radio.as_mut() {
                    r.title.clear();
                    r.mem.remove(&r.key);
                } else {
                    self.load(cx);
                }
                cx.toast(i18n::tr("Manual lyrics removed"));
            }
            "save-lrc" => self.save_lrc(cx, false),
            "embed" => self.embed(cx, false),
            _ => {}
        }
    }
    fn wants_tick(&self, cx: &Ctx) -> bool {
        if self.search.task.is_running()
            || self.task.is_running()
            || self.radio.as_ref().is_some_and(|r| r.task.is_running())
        {
            return true;
        }
        if !cx.app.global::<crate::Playback>().get_playing() {
            return false;
        }
        if self.radio.is_some() && cx.get("radio-mode") != "Off" {
            return true;
        }
        self.lrc.is_some() && !self.plain()
    }
    fn tick(&mut self, cx: &Ctx) {
        self.search_tick(cx);
        let np = crate::nowplaying::current_id();
        if np != self.np_id {
            self.np_id = np;
            self.now_playing(cx);
        }
        if self.radio.is_some() && cx.get("radio-mode") != "Off" {
            self.radio_result(cx);
            self.radio_tick(cx);
        }
        if let Some((key, res)) = self.task.poll() {
            if Some(&key) == self.path.as_ref() {
                self.online_result(cx, res);
            }
        }
        if self.lrc.is_none() || self.plain() {
            return; // plain lyrics: nothing to highlight
        }
        let now: f64 = cx.player.mpv.get_property("time-pos").unwrap_or(0.0);
        let t = if self.radio.is_some() {
            match self.anchor.lyrics_time(now, self.offset) {
                Some(t) => t,
                None => return,
            }
        } else {
            now - self.offset
        };
        let Some(l) = &self.lrc else { return };
        let i = l.index_at(t + 0.15);
        if i != self.index {
            self.index = i;
            cx.app
                .global::<crate::Lyrics>()
                .set_index(i.map(|i| i as i32).unwrap_or(-1));
        }
        self.update_words(cx, t + 0.05);
    }
}
