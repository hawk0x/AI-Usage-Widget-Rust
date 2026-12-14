// Smoke-test drivers (AIW_FRAMES_DIR, AIW_CLICK_ALL): developer switches, not used in normal runs.
// Split out of main.rs: these are methods of AppRuntime (defined there).

use super::*;

impl AppRuntime {
    /// Smoke-test animation capture: AIW_FRAMES_DIR gets card-NNN.bmp and pill-NNN.bmp
    /// for AIW_FRAMES_N ticks (default 40), after AIW_FRAMES_SKIP ticks.
    pub(crate) fn capture_frame(&mut self) {
        if !self.smoke {
            return;
        }
        let Ok(dir) = std::env::var("AIW_FRAMES_DIR") else { return };
        let n: u32 = std::env::var("AIW_FRAMES_N").ok().and_then(|s| s.parse().ok()).unwrap_or(40);
        let skip: u32 = std::env::var("AIW_FRAMES_SKIP").ok().and_then(|s| s.parse().ok()).unwrap_or(10);
        self.frames_done += 1;
        if self.frames_done <= skip || self.frames_done > skip + n {
            return;
        }
        let k = self.frames_done - skip;
        let d = std::path::Path::new(&dir);
        if self.flyout_open {
            let _ = self.card_surf.save_bmp(&d.join(format!("card-{:03}.bmp", k)));
        }
        let _ = self.pill_surf.save_bmp(&d.join(format!("pill-{:03}.bmp", k)));
    }

    pub(crate) fn click_all_step(&mut self) {
        let Some(mut ca) = self.click_all.take() else { return };
        if !self.settings_ui.open {
            self.open_settings();
            self.click_all = Some(ca);
            return;
        }
        // AIW_CLICK_ONLY=<id>: just that control (also the ones that open folders and links)
        let only = std::env::var("AIW_CLICK_ONLY").ok();
        let skip = |id: &str| match &only {
            Some(o) => id != o,
            None => id.starts_with("set:open_") || id == "set:github_orig" || id == "set:close" || id == "set:save" || id == "set:drag" || id.starts_with("set:tab:"),
        };
        let scale = self.dialog_scale(self.settings_hwnd);
        let tab = self.settings_ui.tab;
        let next = self
            .settings_surf
            .hits
            .iter()
            .find(|h| !skip(&h.id) && !ca.done.contains(&format!("{}|{}", tab, h.id)))
            .map(|h| (h.id.clone(), h.rect));
        match next {
            Some((id, r)) => {
                ca.done.insert(format!("{}|{}", tab, id));
                ca.clicks += 1;
                crate::log::write_widget_log("clickall", &format!("{} {}", tab, id));
                let (x, y) = (((r.x + r.w / 2.0) * scale) as i32, ((r.y + r.h / 2.0) * scale) as i32);
                self.on_mouse_move(self.settings_hwnd, x, y);
                self.on_mouse_up(self.settings_hwnd, x, y);
                if !self.settings_ui.open {
                    self.open_settings();
                }
                if self.settings_ui.tab != tab {
                    // A control that switched tabs: go back to the one being worked through
                    let back = format!("set:tab:{}", tab);
                    let root = self.root_dir.clone();
                    self.settings_ui.handle_click(&back, &mut self.cfg, &root);
                    self.render_settings(false);
                }
            }
            None if ca.scrolls < 8 && self.settings_ui.scroll_y < self.settings_ui.max_scroll => {
                ca.scrolls += 1;
                self.settings_ui.scroll(-260.0);
                self.render_settings(false);
            }
            None => {
                // This tab is done: the next one
                let tabs: Vec<String> = self.settings_surf.hits.iter().filter(|h| h.id.starts_with("set:tab:")).map(|h| h.id.clone()).collect();
                ca.tab_idx += 1;
                ca.scrolls = 0;
                match tabs.get(ca.tab_idx) {
                    Some(t) => {
                        let root = self.root_dir.clone();
                        self.settings_ui.handle_click(t, &mut self.cfg, &root);
                        self.settings_ui.scroll_y = 0.0;
                        self.render_settings(false);
                    }
                    None => {
                        crate::log::write_widget_log("clickall", &format!("done: {} clicks", ca.clicks));
                        self.shutdown();
                        return;
                    }
                }
            }
        }
        self.click_all = Some(ca);
    }
}

/// Smoke-test driver state for AIW_CLICK_ALL (see AppRuntime::click_all_step).
#[derive(Default)]
pub(crate) struct ClickAll {
    done: std::collections::HashSet<String>,
    tab_idx: usize,
    scrolls: u32,
    clicks: u32,
}
