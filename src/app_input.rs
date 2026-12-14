// Mouse, tray and pet-menu input for the widget's windows.
// Split out of main.rs: these are methods of AppRuntime (defined there).

use super::*;

impl AppRuntime {
    pub(crate) fn handle_tray_command(&mut self, cmd: u32) {
        match cmd {
            CMD_TRAY_TOGGLE => self.toggle_flyout(),
            CMD_TRAY_SETTINGS => self.open_settings(),
            CMD_TRAY_RESET_POS => {
                self.cfg.pill_left = None;
                self.cfg.pill_top = None;
                self.cfg.flyout_left = None;
                self.cfg.flyout_top = None;
                self.cfg_store.save(&self.cfg);
                self.sync_dock_flags();
                self.render_pill();
                if self.flyout_open {
                    self.render_card(true);
                }
            }
            CMD_TRAY_OPEN_FOLDER => open_url_or_path(&self.root_dir.to_string_lossy()),
            CMD_TRAY_EXIT => self.shutdown(),
            _ => {}
        }
    }

    pub(crate) fn handle_mascot_menu(&mut self) {
        let app_id = self.focused_app.clone();
        let skins = skins_for_app(&self.root_dir, &self.cfg, &app_id);
        let cur_skin = self.cfg.app(&app_id).skin.clone();
        let cmd = self.tray.show_mascot_menu(
            &self.cfg.language,
            &app_id,
            &skins,
            &cur_skin,
            self.mascot.force_mood,
        );
        if cmd == 0 {
            return;
        }
        if cmd == CMD_TRAY_SETTINGS {
            self.open_settings();
            return;
        }
        if cmd >= CMD_SKIN_BASE && cmd < CMD_ACT_BASE {
            let idx = (cmd - CMD_SKIN_BASE) as usize;
            if let Some((_, sk)) = skins.get_index(idx) {
                self.cfg.app_mut(&app_id).skin = sk.id.clone();
                self.cfg_store.save(&self.cfg);
            }
        } else if cmd >= CMD_ACT_BASE && cmd < CMD_MOOD_BASE {
            let idx = (cmd - CMD_ACT_BASE) as usize;
            if let Some(&act) = MASCOT_MENU_ACTS.get(idx) {
                self.mascot.start_act(act);
            }
        } else if cmd >= CMD_MOOD_BASE && cmd < CMD_SKY_BASE {
            let idx = (cmd - CMD_MOOD_BASE) as usize;
            if let Some(&md) = MASCOT_MENU_MOODS.get(idx) {
                self.mascot.force_mood = if md == "auto" { None } else { Some(md) };
            }
        } else if cmd >= CMD_SKY_BASE {
            let idx = (cmd - CMD_SKY_BASE) as usize;
            if let Some(&(_, tag)) = MASCOT_MENU_SKY.get(idx) {
                if tag == "live" {
                    self.sky.set_preview(None, None);
                } else if let Some(ph) = tag.strip_prefix("p:") {
                    let cur_wx = self.sky.force_wx;
                    self.sky.set_preview(Some(ph), cur_wx);
                } else if let Some(wx_s) = tag.strip_prefix("w:") {
                    if let Ok(code) = wx_s.parse::<i32>() {
                        let cur_ph = self.sky.force_phase.clone();
                        self.sky.set_preview(cur_ph.as_deref(), Some(code));
                    }
                }
            }
        }
    }

    pub(crate) fn on_mouse_down(&mut self, hwnd: HWND, x: i32, y: i32) {
        let target_opt = if hwnd == self.pill_hwnd {
            Some(DragTarget::Pill)
        } else if hwnd == self.card_hwnd {
            let scale = self.card_scale();
            let hit = self.card_surf.hit_test(x, y, scale).map(|h| h.id.clone());
            if matches!(hit.as_deref(), None | Some("card:drag") | Some("card:noop")) {
                Some(DragTarget::Card)
            } else {
                None
            }
        } else if hwnd == self.settings_hwnd {
            let scale = self.dialog_scale(hwnd);
            let hit = self.settings_surf.hit_test(x, y, scale).map(|h| h.id.clone());
            if hit.as_deref() == Some("set:drag") {
                Some(DragTarget::Settings)
            } else {
                None
            }
        } else if hwnd == self.panel_hwnd {
            let scale = self.dialog_scale(hwnd);
            let hit = self.panel_surf.hit_test(x, y, scale).map(|h| h.id.clone());
            if hit.as_deref() == Some("pnl:drag") {
                Some(DragTarget::Panel)
            } else {
                None
            }
        } else {
            None
        };

        if let Some(target) = target_opt {
            unsafe {
                let mut cur = POINT::default();
                let mut wr = RECT::default();
                if GetCursorPos(&mut cur).is_ok() && GetWindowRect(hwnd, &mut wr).is_ok() {
                    let _ = SetCapture(hwnd);
                    self.drag = Some(DragState {
                        target,
                        hwnd,
                        start_cursor: cur,
                        start_win: (wr.left, wr.top),
                        moved: false,
                    });
                }
            }
        }
    }

    pub(crate) fn on_mouse_move(&mut self, hwnd: HWND, x: i32, y: i32) {
        if let Some(ref mut d) = self.drag {
            if d.hwnd == hwnd {
                unsafe {
                    let mut cur = POINT::default();
                    if GetCursorPos(&mut cur).is_ok() {
                        let dx = cur.x - d.start_cursor.x;
                        let dy = cur.y - d.start_cursor.y;
                        if dx.abs() > 3 || dy.abs() > 3 {
                            d.moved = true;
                        }
                        if d.moved {
                            let nx = d.start_win.0 + dx;
                            let ny = d.start_win.1 + dy;
                            let _ = SetWindowPos(
                                hwnd,
                                HWND_TOPMOST,
                                nx,
                                ny,
                                0,
                                0,
                                SWP_NOSIZE | SWP_NOACTIVATE,
                            );
                            if d.target == DragTarget::Pill {
                                self.pill_dock.enabled.store(false, Ordering::Relaxed);
                            }
                        }
                    }
                }
                return;
            }
        }

        if hwnd == self.pill_hwnd {
            let scale = self.pill_scale();
            let hand = self
                .pill_surf
                .hit_test(x, y, scale)
                .map(|h| h.hand_cursor)
                .unwrap_or(false);
            self.want_hand_cursor = hand;
        } else if hwnd == self.card_hwnd {
            let scale = self.card_scale();
            let lx = x as f32 / scale;
            let ly = y as f32 / scale;
            self.card_mouse_over = true;
            self.mascot.idle_since = Instant::now();

            if self.card_layout.mascot_area.contains(lx, ly) {
                self.card_mouse_in_mascot = Some(lx - self.card_layout.mascot_area.x);
            } else {
                self.card_mouse_in_mascot = None;
            }

            if let Some(hc) = self.card_layout.hist_chart {
                if hc.contains(lx, ly) {
                    self.card_hist_hover_x = Some(lx - hc.x);
                } else {
                    self.card_hist_hover_x = None;
                }
            } else {
                self.card_hist_hover_x = None;
            }

            if let Some(hit) = self.card_surf.hit_test(x, y, scale) {
                self.want_hand_cursor = hit.hand_cursor;
                self.card_hover_tip = if hit.tooltip.is_empty() {
                    None
                } else {
                    Some((hit.tooltip.clone(), lx, ly))
                };
            } else {
                self.want_hand_cursor = false;
                self.card_hover_tip = None;
            }
        } else if hwnd == self.settings_hwnd {
            let scale = self.dialog_scale(hwnd);
            let lx = x as f32 / scale;
            let ly = y as f32 / scale;
            let prev_hov = self.settings_ui.hovered_id.clone();
            if let Some(hit) = self.settings_surf.hit_test(x, y, scale) {
                self.want_hand_cursor = hit.hand_cursor;
                self.settings_ui.hovered_id = hit.id.clone();
                self.settings_hover_tip = if hit.tooltip.is_empty() {
                    None
                } else {
                    Some((hit.tooltip.clone(), lx, ly))
                };
            } else {
                self.want_hand_cursor = false;
                self.settings_ui.hovered_id.clear();
                self.settings_hover_tip = None;
            }
            if self.settings_ui.hovered_id != prev_hov || self.settings_hover_tip.is_some() {
                self.render_settings(false);
            }
        } else if hwnd == self.popup_hwnd {
            let scale = self.dialog_scale(hwnd);
            self.want_hand_cursor = self.popup_surf.hit_test(x, y, scale).map(|h| h.hand_cursor).unwrap_or(false);
        } else if hwnd == self.panel_hwnd {
            let scale = self.dialog_scale(hwnd);
            self.want_hand_cursor = self
                .panel_surf
                .hit_test(x, y, scale)
                .map(|h| h.hand_cursor)
                .unwrap_or(false);
        }
    }

    pub(crate) fn on_mouse_up(&mut self, hwnd: HWND, x: i32, y: i32) {
        if let Some(d) = self.drag.take() {
            unsafe {
                let _ = ReleaseCapture();
            }
            if d.moved {
                unsafe {
                    let mut wr = RECT::default();
                    if GetWindowRect(d.hwnd, &mut wr).is_ok() {
                        match d.target {
                            DragTarget::Pill => {
                                self.cfg.pill_left = Some(wr.left as f64);
                                self.cfg.pill_top = Some(wr.top as f64);
                                self.cfg_store.save(&self.cfg);
                                self.sync_dock_flags();
                            }
                            DragTarget::Card => {
                                self.cfg.flyout_left = Some(wr.left as f64);
                                self.cfg.flyout_top = Some(wr.top as f64);
                                self.cfg_store.save(&self.cfg);
                            }
                            _ => {}
                        }
                    }
                }
                return;
            }
        }

        if hwnd == self.pill_hwnd {
            let scale = self.pill_scale();
            if let Some(hit_id) = self.pill_surf.hit_test(x, y, scale).map(|h| h.id.clone()) {
                if hit_id == "pill:toggle" {
                    self.toggle_flyout();
                } else if let Some(aid) = hit_id.strip_prefix("pill:app:") {
                    self.pinned_idle_app = None;
                    if self.focused_app == aid && self.flyout_open {
                        self.toggle_flyout();
                    } else {
                        self.focused_app = aid.to_string();
                        if !self.flyout_open {
                            self.flyout_open = true;
                            self.render_card(true);
                        } else {
                            self.render_card(false);
                        }
                        self.render_pill();
                    }
                }
            }
        } else if hwnd == self.card_hwnd {
            let scale = self.card_scale();
            let Some(hit_id) = self.card_surf.hit_test(x, y, scale).map(|h| h.id.clone()) else {
                return;
            };
            if hit_id == "card:exit" {
                self.shutdown();
            } else if hit_id == "card:hide" {
                self.toggle_flyout();
            } else if hit_id == "card:toggle" {
                self.cfg.expanded = !self.cfg.expanded;
                self.cfg_store.save(&self.cfg);
                if self.cfg.expanded && self.focused_app == "claude" {
                    self.history.maybe_scan_projects();
                }
                self.render_card(false);
            } else if hit_id == "card:settings" {
                self.open_settings();
            } else if hit_id == "card:panel" {
                self.open_panel();
            } else if hit_id == "card:mascot" {
                let order = self.cfg.pet_order.clone();
                self.mascot.click(&order);
                self.render_card(false);
            } else if hit_id == "card:claude_update" {
                self.online.start_claude_update();
            } else if hit_id == "card:widget_update" {
                if let Some(rel) = self.online.widget_release() {
                    if !self.smoke {
                        self.online.start_widget_update(&rel);
                    }
                }
                self.render_card(false);
            } else if let Some(aid) = hit_id.strip_prefix("card:tab:") {
                self.pinned_idle_app = None;
                self.focused_app = aid.to_string();
                self.update_tray_from_focused();
                self.render_card(false);
                self.render_pill();
            } else if let Some(aid) = hit_id.strip_prefix("card:peek:") {
                self.pinned_idle_app = Some(aid.to_string());
                self.focused_app = aid.to_string();
                self.render_card(false);
            } else if let Some(url) = hit_id.strip_prefix("card:url:") {
                open_url_or_path(url);
            }
        } else if hwnd == self.settings_hwnd {
            let scale = self.dialog_scale(hwnd);
            if let Some(hit_id) = self.settings_surf.hit_test(x, y, scale).map(|h| h.id.clone()) {
                let root = self.root_dir.clone();
                let (changed, closed, scan_pc) =
                    self.settings_ui.handle_click(&hit_id, &mut self.cfg, &root);
                if scan_pc {
                    self.panel_ui.scan_pc_now(&self.cfg);
                    self.open_panel();
                    self.panel_ui.tab = "tips";
                    self.render_panel(false);
                }
                if changed {
                    self.cfg_store.save(&self.cfg);
                    self.sync_dock_flags();
                    self.refresh_telemetry();
                    self.render_pill();
                    if self.flyout_open {
                        self.render_card(false);
                    }
                }
                if closed {
                    set_window_visible(self.settings_hwnd, false, true, false);
                } else {
                    self.render_settings(false);
                }
            }
        } else if hwnd == self.popup_hwnd {
            let scale = self.dialog_scale(hwnd);
            if let Some(hit_id) = self.popup_surf.hit_test(x, y, scale).map(|h| h.id.clone()) {
                match self.panel_ui.handle_popup_click(&hit_id, &self.cfg) {
                    crate::panel::PopupAction::OpenReminders => {
                        self.render_popups();
                        self.open_panel();
                    }
                    crate::panel::PopupAction::Redraw => {
                        self.render_popups();
                        if self.panel_ui.open {
                            self.render_panel(false);
                        }
                    }
                    crate::panel::PopupAction::None => {}
                }
            }
        } else if hwnd == self.panel_hwnd {
            let scale = self.dialog_scale(hwnd);
            if let Some(hit_id) = self.panel_surf.hit_test(x, y, scale).map(|h| h.id.clone()) {
                let closed = self.panel_ui.handle_click(&hit_id, &self.cfg);
                if closed {
                    set_window_visible(self.panel_hwnd, false, true, false);
                } else {
                    self.render_panel(false);
                }
            }
        }
    }

    pub(crate) fn on_right_up(&mut self, hwnd: HWND, x: i32, y: i32) {
        if hwnd == self.pill_hwnd {
            let cmd = self.tray.show_tray_menu(&self.cfg.language);
            self.handle_tray_command(cmd);
        } else if hwnd == self.card_hwnd {
            let scale = self.card_scale();
            let hit = self.card_surf.hit_test(x, y, scale).map(|h| h.id.clone());
            if hit.as_deref() == Some("card:mascot") {
                self.handle_mascot_menu();
            } else {
                let cmd = self.tray.show_tray_menu(&self.cfg.language);
                self.handle_tray_command(cmd);
            }
        }
    }
}
