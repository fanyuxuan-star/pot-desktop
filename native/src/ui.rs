use crate::{app::*, plugins::Plugin};
use eframe::egui::{self as eg, *};
use std::process::Command;
struct Palette {
    bg: Color32,
    ink: Color32,
    muted: Color32,
    accent: Color32,
    light: Color32,
    edge: Color32,
    green: Color32,
    red: Color32,
    white: Color32,
}
fn colors(dark: bool) -> Palette {
    let c = Color32::from_rgb;
    if dark {
        Palette {
            bg: c(19, 24, 33),
            ink: c(230, 236, 246),
            muted: c(156, 173, 195),
            accent: c(120, 175, 255),
            light: c(35, 58, 88),
            edge: c(49, 61, 79),
            green: c(72, 208, 157),
            red: c(255, 142, 131),
            white: c(28, 35, 47),
        }
    } else {
        Palette {
            bg: c(243, 246, 251),
            ink: c(26, 40, 65),
            muted: c(87, 105, 132),
            accent: c(42, 92, 210),
            light: c(230, 238, 255),
            edge: c(220, 229, 241),
            green: c(10, 139, 103),
            red: c(188, 64, 52),
            white: Color32::WHITE,
        }
    }
}
fn pal(ui: &Ui) -> Palette {
    colors(ui.visuals().dark_mode)
}
pub fn theme(ctx: &Context, mode: usize, font: usize) {
    let mut fonts = FontDefinitions::default();
    if let Some(data) = crate::desktop::font(font).or_else(|| crate::desktop::font(0)) {
        fonts
            .font_data
            .insert("system".into(), FontData::from_static(data).into());
        let family = fonts.families.get_mut(&FontFamily::Proportional).unwrap();
        family.insert(0, "system".into());
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(match mode {
        1 => ThemePreference::Dark,
        2 => ThemePreference::System,
        _ => ThemePreference::Light,
    });
    ctx.all_styles_mut(|s| {
        let tone = colors(s.visuals.dark_mode);
        s.spacing.item_spacing = vec2(8., 7.);
        s.spacing.button_padding = vec2(10., 5.);
        s.spacing.interact_size.y = 30.;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        s.visuals.override_text_color = Some(tone.ink);
        s.visuals.selection.bg_fill = if s.visuals.dark_mode {
            Color32::from_rgb(39, 65, 100)
        } else {
            Color32::from_rgb(191, 212, 255)
        };
        s.visuals.selection.stroke = Stroke::new(1_f32, tone.accent);
        s.visuals.widgets.inactive.weak_bg_fill = tone.bg;
        s.visuals.widgets.inactive.bg_stroke = Stroke::new(1_f32, tone.edge);
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, tone.edge);
        s.visuals.widgets.hovered.weak_bg_fill = tone.light;
        s.visuals.widgets.hovered.bg_stroke = Stroke::new(1_f32, tone.accent);
        s.visuals.extreme_bg_color = tone.bg;
        for w in [
            &mut s.visuals.widgets.hovered,
            &mut s.visuals.widgets.active,
            &mut s.visuals.widgets.inactive,
        ] {
            w.corner_radius = CornerRadius::same(7);
        }
    });
}
fn txt(t: impl Into<String>, size: f32, c: Color32) -> RichText {
    RichText::new(t).size(size).color(c)
}
fn card(ui: &Ui) -> Frame {
    Frame::new()
        .fill(pal(ui).white)
        .stroke(Stroke::new(1_f32, pal(ui).edge))
        .corner_radius(14)
        .inner_margin(16)
}
fn btn(ui: &mut Ui, t: &str) -> Response {
    ui.add(
        Button::new(txt(t, 14., pal(ui).muted))
            .stroke(Stroke::NONE)
            .corner_radius(7),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}
fn primary(ui: &mut Ui, t: &str) -> bool {
    ui.add(
        Button::new(txt(t, 15., Color32::WHITE).strong())
            .fill(Color32::from_rgb(45, 94, 218))
            .min_size(vec2(115., 36.))
            .corner_radius(9),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
    .clicked()
}
fn right(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    ui.with_layout(Layout::right_to_left(Align::Center), f);
}
fn title(ui: &mut Ui, t: &str) {
    ui.label(txt(t, 16., pal(ui).ink).strong());
}
fn small(ui: &mut Ui, t: impl Into<String>) {
    ui.label(txt(t, 13., pal(ui).muted));
}

impl App {
    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            if let Some(logo) = &self.logo {
                ui.image((logo.id(), vec2(32., 32.)));
            }
            ui.label(txt("Pot", 23., pal(ui).ink).strong());
            ui.add_space(14.);
            for (i, t) in ["翻译", "历史", "服务", "设置"].iter().enumerate() {
                let active = self.current == i;
                let b = Button::new(txt(
                    *t,
                    15.,
                    if active {
                        pal(ui).accent
                    } else {
                        pal(ui).muted
                    },
                ))
                .fill(if active { pal(ui).light } else { pal(ui).white })
                .stroke(Stroke::NONE)
                .min_size(vec2(62., 34.))
                .corner_radius(9);
                if ui
                    .add(b)
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    if !active {
                        self.stop_speech();
                        self.mimo_key.clear();
                    }
                    self.current = i;
                    self.confirm = false;
                }
            }
            right(ui, |ui| {
                if btn(ui, if self.pin { "已置顶" } else { "置顶" }).clicked() {
                    self.pin = !self.pin;
                    self.ctx
                        .send_viewport_cmd(ViewportCommand::WindowLevel(if self.pin {
                            WindowLevel::AlwaysOnTop
                        } else {
                            WindowLevel::Normal
                        }));
                }
            });
        });
    }
    fn choose(&mut self, ui: &mut Ui, k: usize) {
        let old = self.state.selected[k].clone();
        ComboBox::from_id_salt(("provider", k))
            .selected_text(&old)
            .width(184.)
            .truncate()
            .show_ui(ui, |ui| {
                for p in self.list.iter().filter(|p| p.kind == KINDS[k]) {
                    ui.selectable_value(&mut self.state.selected[k], p.name.clone(), &p.name);
                }
            });
        if self.state.selected[k] != old {
            self.stop_speech();
            if k == 0 {
                self.comparing = false;
                self.invalidate()
            }
            self.save();
        }
    }
    fn translate_page(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(txt("自动识别", 15., pal(ui).ink));
            ui.label(txt("→", 21., pal(ui).muted));
            let before = self.state.lang;
            ComboBox::from_id_salt("lang")
                .selected_text(LANGS[before].1)
                .width(112.)
                .show_ui(ui, |ui| {
                    for (i, (_, name)) in LANGS.iter().enumerate() {
                        ui.selectable_value(&mut self.state.lang, i, *name);
                    }
                });
            if before != self.state.lang {
                self.invalidate();
                self.save();
            }
            right(ui, |ui| self.choose(ui, 0));
        });
        ui.add_space(5.);
        let h = if self.comparing || self.state.compact {
            76.
        } else {
            ((ui.available_height() - 248.) * 0.45).max(98.)
        };
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                title(ui, "原文");
                small(ui, format!("{} 字", self.input.chars().count()));
                right(ui, |ui| {
                    if btn(ui, "清空").clicked() {
                        self.input.clear();
                        self.invalidate();
                        self.focus = true
                    }
                    if btn(
                        ui,
                        if self.reading(0) {
                            "停止朗读"
                        } else {
                            "朗读"
                        },
                    )
                    .clicked()
                    {
                        self.read(0, &self.input.clone())
                    }
                    if btn(ui, "截图识别")
                        .on_hover_text("拖动框选，松开自动识别 · Esc 或右键取消")
                        .clicked()
                    {
                        if let Some(control) = &self.control {
                            if let Err(e) = control.snip() {
                                self.note(e, true);
                            }
                        }
                    }
                    if btn(ui, "粘贴")
                        .on_hover_text("粘贴文字，或识别剪贴板中的图片")
                        .clicked()
                    {
                        match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                            Ok(s) => {
                                self.invalidate();
                                self.input = s
                            }
                            Err(_) => self.launch(1, String::new()),
                        }
                    }
                });
            });
            ScrollArea::vertical()
                .id_salt("in")
                .max_height(h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let edit = TextEdit::multiline(&mut self.input)
                        .frame(false)
                        .desired_width(f32::INFINITY)
                        .hint_text("输入或粘贴文字，也可以拖入一张图片…")
                        .font(FontId::proportional(self.state.size as f32));
                    let response = ui.add_sized([ui.available_width(), h], edit);
                    if self.focus {
                        response.request_focus();
                        self.focus = false;
                    }
                    if response.changed() {
                        self.invalidate()
                    }
                });
        });
        ui.horizontal(|ui| {
            let route = self.provider(0).map(|p| p.route()).unwrap_or("未找到服务");
            let other: Vec<_> = self
                .list
                .iter()
                .filter(|p| {
                    p.kind == "translate"
                        && p.name != self.state.selected[0]
                        && self.state.compare.contains(&p.name)
                })
                .take(2)
                .map(|p| p.name.clone())
                .collect();
            if other.is_empty() {
                ui.label(txt(route, 13., pal(ui).muted));
                if btn(ui, "+ 对比")
                    .on_hover_text("在服务页选择其他引擎")
                    .clicked()
                {
                    self.current = 2
                }
            } else {
                if ui
                    .checkbox(
                        &mut self.comparing,
                        format!("对比 · {} 个引擎", other.len() + 1),
                    )
                    .on_hover_text(other.join(" / "))
                    .changed()
                {
                    self.invalidate()
                }
            }
            right(ui, |ui| {
                if self.working.is_some() {
                    if btn(ui, "停止等待").clicked() {
                        self.invalidate();
                        self.note("已忽略本次结果", false)
                    }
                    ui.spinner();
                } else {
                    if primary(ui, "翻 译") {
                        self.translate()
                    }
                    small(
                        ui,
                        if self.state.enter {
                            "Enter"
                        } else {
                            "Ctrl + Enter"
                        },
                    );
                }
            });
        });
        if self.comparing {
            let names = self
                .list
                .iter()
                .filter(|p| {
                    p.kind == "translate"
                        && p.name != self.state.selected[0]
                        && self.state.compare.contains(&p.name)
                })
                .take(2)
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join("、");
            small(ui, format!("原文也会发送到：{names}"));
        }

        let out_h = (ui.available_height() - 71.).max(95.);
        let multiple = self.results.len() > 1;
        let mut speak = None;
        let mut copied = false;
        for i in 0..self.results.len().max(1) {
            let row = self.results.get(i);
            let text = row.map(|r| r.text.as_str()).unwrap_or(&self.output);
            ui.push_id(("translation", i), |ui| {
                card(ui).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if let Some(row) = row {
                            ui.add(
                                Label::new(
                                    txt(
                                        row.name.chars().take(13).collect::<String>(),
                                        15.,
                                        pal(ui).accent,
                                    )
                                    .strong(),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&row.name);
                            if let Some(ms) = row.elapsed {
                                small(ui, format!("{ms} ms"))
                            } else {
                                ui.spinner();
                            }
                        } else {
                            title(ui, "译文");
                            if !self.result_caption.is_empty() {
                                small(ui, &self.result_caption)
                            }
                        }
                        right(ui, |ui| {
                            if btn(ui, "复制译文").clicked() && !text.is_empty() {
                                self.ctx.copy_text(text.to_string());
                                copied = true;
                            }
                            if btn(
                                ui,
                                if self.reading(i + 1) {
                                    "停止朗读"
                                } else {
                                    "朗读"
                                },
                            )
                            .clicked()
                                && !text.is_empty()
                            {
                                speak = Some((i + 1, text.to_string()));
                            }
                        });
                    });
                    if let Some(r) = row.filter(|r| !r.error.is_empty()) {
                        ui.label(txt(&r.error, 14., pal(ui).red));
                        return;
                    }
                    ScrollArea::vertical()
                        .id_salt("out")
                        .max_height(if multiple { 185. } else { out_h })
                        .auto_shrink([false, multiple])
                        .show(ui, |ui| {
                            if text.is_empty() {
                                ui.label(txt(
                                    if self.working == Some(0) {
                                        "正在等待翻译服务…"
                                    } else {
                                        "译文将显示在这里"
                                    },
                                    16.,
                                    pal(ui).muted,
                                ));
                            } else {
                                ui.add(
                                    Label::new(txt(text, self.state.size as f32, pal(ui).ink))
                                        .wrap()
                                        .selectable(true),
                                );
                            }
                        });
                })
            });
        }
        if copied {
            self.note("已复制译文", false)
        }
        if let Some((source, text)) = speak {
            self.read(source, &text)
        }
    }
    fn history_page(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.search)
                    .hint_text("搜索原文或译文")
                    .desired_width(200.),
            );
            small(ui, format!("最近 {} 条", self.state.history.len()));
            right(ui, |ui| {
                if self.confirm {
                    if btn(ui, "确定删除").clicked() {
                        self.state.history.clear();
                        self.confirm = false;
                        self.save()
                    }
                    if btn(ui, "取消").clicked() {
                        self.confirm = false
                    }
                } else if btn(ui, "清空历史").clicked() {
                    self.confirm = true
                }
            });
        });
        let query = self.search.to_lowercase();
        let mut restore = None;
        if self.state.history.is_empty() {
            ui.add_space(40.);
            ui.vertical_centered(|ui| small(ui, "还没有记录。翻译成功后会保留最近 100 条。"));
        }
        for (i, r) in self.state.history.iter().enumerate() {
            if !query.is_empty()
                && !r.source.to_lowercase().contains(&query)
                && !r.result.to_lowercase().contains(&query)
            {
                continue;
            }
            ui.push_id(i, |ui| {
                card(ui).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let mins = std::time::UNIX_EPOCH
                        .elapsed()
                        .unwrap_or_default()
                        .as_secs()
                        .saturating_sub(r.time)
                        / 60;
                    let age = if mins < 1 {
                        "刚刚".to_string()
                    } else if mins < 60 {
                        format!("{mins} 分钟前")
                    } else if mins < 1440 {
                        format!("{} 小时前", mins / 60)
                    } else {
                        format!("{} 天前", mins / 1440)
                    };
                    ui.horizontal(|ui| {
                        small(ui, format!("{} · {} · {age}", r.engine, r.target));
                        right(ui, |ui| {
                            if btn(ui, "打开").clicked() {
                                restore = Some(r.clone())
                            }
                            if btn(ui, "复制").clicked() {
                                self.ctx.copy_text(r.result.clone())
                            }
                        });
                    });
                    ui.add(Label::new(txt(&r.source, 14., pal(ui).muted)).truncate());
                    ui.add(
                        Label::new(txt(&r.result, 16., pal(ui).ink))
                            .wrap()
                            .selectable(true),
                    );
                })
            });
        }
        if let Some(r) = restore {
            self.invalidate();
            self.input = r.source;
            self.output = r.result;
            self.result_caption = format!("{} · {}", r.engine, r.target);
            self.current = 0;
        }
    }

    fn update_recording(&mut self, ctx: &Context) {
        let Some(recorder) = &mut self.recording else {
            return;
        };
        let win = crate::desktop::win_down();
        let outcome = ctx.input_mut(|input| {
            if !input.focused
                || input.pointer.any_pressed()
                || input.consume_key(Modifiers::NONE, eg::Key::Escape)
                || input.events.iter().any(|e| {
                    matches!(
                        e,
                        Event::Key {
                            key: eg::Key::Escape,
                            pressed: true,
                            ..
                        }
                    )
                })
            {
                return Ok(Some(None));
            }
            for event in &input.events {
                recorder.event(event, win)?;
            }
            input.events.retain(|e| {
                !matches!(
                    e,
                    Event::Key { .. } | Event::Text(_) | Event::Paste(_) | Event::Copy | Event::Cut
                )
            });
            if recorder.released(input.modifiers, win)
                && !crate::desktop::main_held(&recorder.candidate)
            {
                return Ok(Some(Some((recorder.slot, recorder.candidate.clone()))));
            }
            Ok(None)
        });
        match outcome {
            Ok(Some(None)) => {
                self.record(None);
                self.note("已取消录制", false)
            }
            Ok(Some(Some((slot, name)))) => {
                self.shortcuts.keys[slot] = name;
                self.apply_keys();
            }
            Err(e) => self.shortcut_failure(e),
            Ok(None) => ctx.request_repaint_after(std::time::Duration::from_millis(32)),
        }
    }
    fn settings(&mut self, ui: &mut Ui) {
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, "界面与阅读");
            let before = (
                self.state.theme,
                self.state.font,
                self.state.size,
                self.state.compact,
            );
            ui.horizontal(|ui| {
                ui.label("外观");
                for (i, s) in ["浅色", "深色", "跟随系统"].iter().enumerate() {
                    ui.selectable_value(&mut self.state.theme, i, *s);
                }
                right(ui, |ui| {
                    ui.checkbox(&mut self.state.compact, "紧凑布局");
                });
            });
            ui.horizontal(|ui| {
                ui.label("字体");
                let names = ["微软雅黑", "宋体", "黑体"];
                ComboBox::from_id_salt("typeface")
                    .selected_text(names[self.state.font])
                    .width(116.)
                    .show_ui(ui, |ui| {
                        for (i, name) in names.iter().enumerate() {
                            ui.selectable_value(&mut self.state.font, i, *name);
                        }
                    });
                ui.add_space(4.);
                ui.label("正文字号");
                ui.add(Slider::new(&mut self.state.size, 14..=28));
            });
            ui.label(txt(
                "早上好，今天的计划   Good morning.",
                self.state.size as f32,
                pal(ui).ink,
            ));
            if before
                != (
                    self.state.theme,
                    self.state.font,
                    self.state.size,
                    self.state.compact,
                )
            {
                if before.0 != self.state.theme || before.1 != self.state.font {
                    theme(&self.ctx, self.state.theme, self.state.font);
                }
                self.save();
            }
        });
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, "自动翻译");
            let before = (
                self.state.auto_selection,
                self.state.auto_ocr,
                self.state.auto,
                self.state.speak_selection,
                self.state.speak_ocr,
            );
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.state.auto_selection, "划词后");
                ui.checkbox(&mut self.state.auto_ocr, "截图识别后");
                ui.checkbox(&mut self.state.auto, "剪贴板快捷键");
            });
            small(ui, "仅使用主翻译服务，手动输入仍需确认。");
            ui.add_space(2.);
            ui.separator();
            title(ui, "英文原文自动朗读");
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.state.speak_selection, "划词后");
                ui.checkbox(&mut self.state.speak_ocr, "截图识别后");
            });
            if let Some(p) = self.provider(2) {
                let mode = match p.driver.as_str() {
                    "mimo" => "原文会发送至小米",
                    "windows" => "本机播放",
                    _ => "原文会交给此插件",
                };
                small(ui, format!("{}  ·  {mode}  ·  Esc 停止", p.name));
            }
            if before
                != (
                    self.state.auto_selection,
                    self.state.auto_ocr,
                    self.state.auto,
                    self.state.speak_selection,
                    self.state.speak_ocr,
                )
            {
                self.save();
            }
        });
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                title(ui, "快捷键与唤窗");
                right(ui, |ui| {
                    ui.add_enabled_ui(!self.rebinding, |ui| {
                        if btn(ui, "恢复默认").clicked() {
                            self.shortcuts = Default::default();
                            self.apply_keys();
                        }
                        if btn(ui, "Alt+1 / 2 / 3")
                            .on_hover_text("Alt+1 文字识别，Alt+2 输入翻译，Alt+3 划词翻译")
                            .clicked()
                        {
                            self.shortcuts.alt_numbers();
                            self.apply_keys();
                        }
                    });
                });
            });
            small(
                ui,
                if self.recording.is_some() {
                    "正在录制 · 松开全部按键后自动保存，按 Esc 取消。"
                } else {
                    "点击快捷键，再按下组合键，松开即保存。支持主键盘数字、字母和 F 键。"
                },
            );
            ui.add_enabled_ui(!self.rebinding, |ui| {
                for pair in [[3, 1], [0, 2]] {
                    ui.columns(2, |cols| {
                        for (ui, slot) in cols.iter_mut().zip(pair) {
                            ui.horizontal(|ui| {
                                ui.add_sized([66., 32.], Label::new(crate::desktop::ACTIONS[slot]));
                                let rec = self.recording.as_ref().filter(|r| r.slot == slot);
                                let label = if let Some(r) = rec {
                                    r.label(ui.input(|i| i.modifiers), crate::desktop::win_down())
                                } else {
                                    self.shortcuts.keys[slot].clone()
                                };
                                let palette = pal(ui);
                                let (fg, bg, edge) = if rec.is_some() {
                                    (palette.accent, palette.light, palette.accent)
                                } else {
                                    (palette.ink, palette.bg, palette.edge)
                                };
                                let button = Button::new(txt(label, 14., fg))
                                    .fill(bg)
                                    .stroke(Stroke::new(1_f32, edge))
                                    .corner_radius(8);
                                let response = ui
                                    .add_sized([ui.available_width(), 32.], button)
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                if response.clicked() {
                                    response.surrender_focus();
                                    self.key_warning.clear();
                                    self.record(Some(slot));
                                    self.note(
                                        format!("正在录制：{}", crate::desktop::ACTIONS[slot]),
                                        false,
                                    );
                                }
                            });
                        }
                    });
                }
                ui.add_space(4.);
                if ui
                    .checkbox(
                        &mut self.shortcuts.follow,
                        "唤起时跟随鼠标，在当前屏幕工作区内打开",
                    )
                    .changed()
                {
                    self.apply_keys()
                }
                if ui
                    .checkbox(
                        &mut self.shortcuts.copy,
                        "取不到选区时模拟 Ctrl+C（会替换剪贴板）",
                    )
                    .changed()
                {
                    self.apply_keys()
                }
            });
            if ui
                .checkbox(&mut self.state.enter, "按 Enter 翻译，Shift + Enter 换行")
                .changed()
            {
                self.save()
            }
            if !self.key_warning.is_empty() {
                ui.label(txt(&self.key_warning, 13., pal(ui).red));
            }
        });
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, "后台运行");
            if ui
                .checkbox(&mut self.autostart, "登录 Windows 时启动到托盘")
                .changed()
            {
                if let Err(e) = crate::desktop::set_autostart(self.autostart) {
                    self.autostart = crate::desktop::autostart();
                    self.note(e, true)
                }
            }
            if ui
                .checkbox(&mut self.state.tray_close, "点击关闭按钮时隐藏到托盘")
                .changed()
            {
                self.save()
            }
            small(ui, "Esc 隐藏窗口，托盘左键打开、右键退出。");
            if !self.tray && self.preview.is_none() {
                small(ui, "托盘暂不可用，将最小化到任务栏。")
            }
        });
    }
    fn comparisons(&mut self, ui: &mut Ui) {
        let mut changed = false;
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, "对比翻译");
            small(
                ui,
                "勾选最多两项，和主引擎并行翻译。仅手动开启「对比」后才同时发送原文。",
            );
            for p in self
                .list
                .iter()
                .filter(|p| p.kind == "translate" && p.name != self.state.selected[0])
            {
                let mut checked = self.state.compare.contains(&p.name);
                let n = self
                    .state
                    .compare
                    .iter()
                    .filter(|s| **s != self.state.selected[0])
                    .count();
                if ui
                    .add_enabled(
                        checked || n < 2,
                        Checkbox::new(&mut checked, format!("{}   ·   {}", p.name, p.route())),
                    )
                    .changed()
                {
                    self.state.compare.retain(|v| v != &p.name);
                    if checked {
                        self.state.compare.push(p.name.clone())
                    }
                    changed = true;
                }
            }
        });
        if changed {
            self.comparing = false;
            self.save();
        }
    }

    fn mimo_settings(&mut self, ui: &mut Ui) {
        title(ui, "小米 MiMo · 在线朗读");
        small(ui, "手动或自动朗读时，原文会发送至 api.xiaomimimo.com。");
        ui.horizontal(|ui| {
            ui.label("API Key");
            ui.add(
                TextEdit::singleline(&mut self.mimo_key)
                    .password(true)
                    .hint_text("保存到 Windows 凭据管理器")
                    .desired_width(215.),
            );
            if btn(ui, "保存密钥").clicked() {
                match crate::mimo::save_key(&self.mimo_key) {
                    Ok(()) => {
                        self.mimo_key.clear();
                        self.note("MiMo 密钥已保存", false);
                    }
                    Err(e) => self.note(e, true),
                }
            }
        });
        let m = &mut self.state.mimo;
        let before = m.clone();
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ["预置音色", "音色设计", "音色复刻"].iter().enumerate() {
                ui.selectable_value(&mut m.model, i, *label);
            }
        });
        if m.model == 0 {
            ui.add(TextEdit::singleline(&mut m.voice).hint_text("音色名称 · mimo_default"));
        } else if m.model == 2 {
            small(ui, "朗读时会上传声音样本，请使用已获授权的音频。");
            ui.add(
                TextEdit::singleline(&mut m.sample)
                    .hint_text("本地 WAV / MP3 完整路径")
                    .desired_width(f32::INFINITY),
            );
        }
        ui.add(
            TextEdit::singleline(&mut m.style)
                .hint_text("风格指令（可选），如：语速稍慢，发音清晰")
                .desired_width(f32::INFINITY),
        );
        if before != *m {
            self.save();
        }
    }
    fn services_page(&mut self, ui: &mut Ui) {
        if self.draft.is_some() {
            self.edit_service(ui);
            return;
        }
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                title(ui, "默认服务");
                right(ui, |ui| {
                    if primary(ui, "+ 添加模型") {
                        self.draft = Some(Plugin::profile())
                    }
                });
            });
            for (k, label) in ["翻译服务", "图片识别  OCR", "语音朗读  TTS"]
                .iter()
                .enumerate()
            {
                ui.horizontal(|ui| {
                    ui.add_sized([114., 30.], Label::new(*label));
                    self.choose(ui, k);
                    if let Some(p) = self.provider(k) {
                        small(ui, p.route());
                        if p.driver == "openai" && btn(ui, "编辑").clicked() {
                            self.draft = Some(p.clone())
                        }
                    }
                });
            }
            ui.separator();
            if self.provider(2).is_some_and(|p| p.driver == "mimo") {
                self.mimo_settings(ui);
                ui.separator();
            }
            if ui
                .checkbox(&mut self.state.remember, "在本机保存最近 100 条翻译记录")
                .changed()
            {
                self.save()
            }
        });
        self.comparisons(ui);
        card(ui).show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.horizontal(|ui|{
                title(ui,"插件");
                small(ui,format!("共 {} 项",self.list.len()));
                right(ui,|ui|{
                    if btn(ui,"重新扫描").clicked(){self.reload();self.note("已刷新服务列表",false)}
                    if btn(ui,"打开插件目录").clicked(){
                        if let Err(e)=Command::new("explorer.exe").arg(self.root.join("plugins")).spawn(){self.note(e.to_string(),true)}
                    }
                });
            });
            small(ui,"每个插件一个文件夹，包含 plugin.json。独立进程以当前用户身份运行，请仅安装信任的插件。");
            for msg in &self.warnings{ui.label(txt(msg,13.,pal(ui).red));}
        });
    }
    fn edit_service(&mut self, ui: &mut Ui) {
        let mut p = self.draft.take().unwrap();
        let mut keep = true;
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, "OpenAI 兼容服务");
            small(ui, "支持内网与外网模型。保存后会切换到新服务。");
            for (label, value, hint) in [
                ("服务名称", &mut p.name, "例如：内网翻译"),
                ("接口地址", &mut p.url, "填到 /v1 或 /chat/completions"),
                ("模型名称", &mut p.model, "填写接口实际使用的模型 ID"),
                (
                    "密钥环境变量（可选）",
                    &mut p.key_env,
                    "例如 POT_API_KEY，勿填写密钥本身",
                ),
            ] {
                ui.label(label);
                ui.add(
                    TextEdit::singleline(value)
                        .hint_text(hint)
                        .desired_width(f32::INFINITY),
                );
            }
            ui.label("自定义提示词（可选）");
            ui.add(
                TextEdit::multiline(&mut p.prompt)
                    .hint_text("留空使用默认翻译提示词，{{target}} 表示目标语言")
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            ui.horizontal(|ui| {
                ui.checkbox(&mut p.direct, "强制直连（不走代理）");
                ui.checkbox(&mut p.stream, "流式输出");
            });
            ui.horizontal(|ui| {
                if primary(ui, "保存并使用") {
                    match self.save_plugin(p.clone()) {
                        Ok(()) => {
                            self.invalidate();
                            self.note("已保存服务", false);
                            keep = false;
                            self.current = 0
                        }
                        Err(e) => self.note(e, true),
                    }
                }
                if btn(ui, "取消").clicked() {
                    keep = false
                }
            });
        });
        if keep {
            self.draft = Some(p)
        }
    }
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.stop_speech();
        if !self.worker {
            return;
        }
        self.worker = false; // send the session once, even if teardown repeats
        use crate::resident::{self, Request};
        let cmd = if self.parking && !self.quitting {
            Request::Sleep(resident::Session::take(self))
        } else {
            Request::Quit
        };
        let _ = resident::request(&cmd);
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.receive();
        if let Some(end) = self.test_until {
            if std::time::Instant::now() >= end {
                self.parking = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        let was_recording = self.recording.is_some();
        if was_recording {
            self.update_recording(ctx);
        }
        if self.probing && !self.quitting {
            if ctx.cumulative_pass_nr() > 2 {
                if let Some(msg) = crate::desktop::monitor_probe(self.probe_phase) {
                    self.monitor_report.push_str(&msg);
                    self.probe_phase += 1;
                } else {
                    self.monitor_report += &format!(
                        "tray={} registration={}\n",
                        self.tray,
                        if self.key_warning.is_empty() {
                            "ok"
                        } else {
                            &self.key_warning
                        }
                    );
                    std::fs::write(self.root.join("monitors.txt"), &self.monitor_report).unwrap();
                    self.quitting = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        let closing = ctx.input(|i| i.viewport().close_requested());
        if self.worker
            && self.tray
            && !self.quitting
            && (self.parking || (closing && self.state.tray_close))
        {
            self.stop_speech();
            let first = !self.parking;
            self.parking = true;
            // Never drop an OCR temporary file, a running translation or a pending
            // shortcut update when the user closes the window. Minimize only until
            // the job completes. A new hotkey clears parking in App::receive.
            if self.working.is_some() || self.rebinding {
                if closing {
                    ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                }
                if closing || first {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            } else if !closing {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        if let Some(step) = self.preview {
            if self.working.is_none() {
                ctx.request_repaint();
                if step % 3 != 2 {
                    if step % 3 == 1 {
                        ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
                    }
                    self.preview = Some(step + 1);
                } else if let Some(img) = ctx.input(|i| {
                    i.events.iter().find_map(|e| match e {
                        eg::Event::Screenshot { image, .. } => Some(image.clone()),
                        _ => None,
                    })
                }) {
                    let pixels: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
                    image::save_buffer(
                        self.root.join(format!("preview-{}.png", self.current)),
                        &pixels,
                        img.width() as u32,
                        img.height() as u32,
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                    if self.current == 0 {
                        self.current = 2;
                        self.preview = Some(3)
                    } else if self.current == 2 {
                        self.current = 3;
                        self.preview = Some(6);
                        self.state.theme = 1;
                        theme(ctx, 1, 0)
                    } else {
                        ctx.send_viewport_cmd(ViewportCommand::Close)
                    }
                }
            }
        }
        if self.current == 0
            && ctx.input_mut(|i| {
                i.consume_key(Modifiers::CTRL, eg::Key::Enter)
                    || (self.state.enter && i.consume_key(Modifiers::NONE, eg::Key::Enter))
            })
        {
            self.translate()
        }
        if !was_recording && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, eg::Key::Escape)) {
            if self.speech.is_some() {
                self.stop_speech();
            } else if self.draft.is_some() {
                self.draft = None
            } else if self.current != 0 {
                self.current = 0
            } else {
                if self.tray {
                    self.parking = true;
                    if self.working.is_some() || self.rebinding {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                        ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    } else {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                } else {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
            }
        }
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.first().and_then(|d| d.path.clone()))
        {
            if path.extension().and_then(|x| x.to_str()).is_some_and(|x| {
                matches!(x.to_lowercase().as_str(), "png" | "jpg" | "jpeg" | "bmp")
            }) {
                self.launch(1, path.to_string_lossy().to_string())
            } else {
                self.note("请拖入 PNG、JPG 或 BMP 图片", true)
            }
        }
        let dark = ctx.style().visuals.dark_mode;
        let tone = colors(dark);
        if self.caption_dark != Some(dark)
            && crate::desktop::style_caption(
                dark,
                [tone.white.r(), tone.white.g(), tone.white.b()],
                [tone.ink.r(), tone.ink.g(), tone.ink.b()],
            )
        {
            self.caption_dark = Some(dark);
        }
        TopBottomPanel::top("header")
            .exact_height(62.)
            .frame(
                Frame::new()
                    .fill(tone.white)
                    .inner_margin(Margin::symmetric(20, 0)),
            )
            .show(ctx, |ui| self.header(ui));
        TopBottomPanel::bottom("status")
            .frame(
                Frame::new()
                    .fill(tone.bg)
                    .inner_margin(Margin::symmetric(22, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let color = if self.failure {
                        pal(ui).red
                    } else if self.working.is_some() {
                        pal(ui).accent
                    } else {
                        pal(ui).green
                    };
                    let (r, _) = ui.allocate_exact_size(vec2(8., 8.), Sense::hover());
                    ui.painter().circle_filled(r.center(), 4., color);
                    ui.add(
                        Label::new(txt(
                            &self.status,
                            13.,
                            if self.failure {
                                pal(ui).red
                            } else {
                                pal(ui).muted
                            },
                        ))
                        .wrap(),
                    );
                    if self.speech.is_some() {
                        right(ui, |ui| {
                            if btn(ui, "停止朗读  Esc").clicked() {
                                self.stop_speech();
                            }
                        });
                    } else if ui.available_width() > 160. {
                        right(ui, |ui| {
                            small(ui, format!("{}   划词", self.state.shortcuts.keys[0]))
                        })
                    }
                });
            });
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(tone.bg)
                    .inner_margin(Margin::symmetric(20, 14)),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .id_salt(("page", self.current))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.state.compact {
                            ui.spacing_mut().item_spacing.y = 4.;
                        }
                        match self.current {
                            0 => self.translate_page(ui),
                            1 => self.history_page(ui),
                            2 => self.services_page(ui),
                            _ => self.settings(ui),
                        }
                    });
            });
    }
}

#[cfg(test)]
mod shortcut_tests {
    use super::*;
    use std::{fs, thread, time::Duration};

    #[test]
    #[ignore = "Windows desktop: native shortcut registration and temporary settings"]
    fn settings_to_windows_and_disk() {
        let dir = std::env::temp_dir().join(format!("pot-bind-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut state = State::default();
        state.shortcuts.keys = ["F17", "F18", "F19", "F20"].map(|k| format!("Alt+Shift+Ctrl+{k}"));
        let path = dir.join("state.json");
        fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();
        let ctx = Context::default();
        let mut app = App::new(ctx.clone(), dir.clone());
        app.current = 3;
        for (slot, key) in [(3, Key::Num1), (1, Key::Num2), (0, Key::Num3)] {
            app.record(Some(slot));
            for (pressed, modifiers) in [(true, Modifiers::ALT), (false, Modifiers::NONE)] {
                let raw = RawInput {
                    modifiers,
                    focused: true,
                    events: vec![Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed,
                        repeat: false,
                        modifiers,
                    }],
                    ..Default::default()
                };
                let _ = ctx.run(raw, |c| app.update_recording(c));
                if pressed {
                    assert!(app.recording.is_some());
                    assert!(!app.rebinding)
                }
            }
            for _ in 0..100 {
                app.receive();
                if !app.rebinding {
                    break;
                }
                thread::sleep(Duration::from_millis(10))
            }
            assert!(app.key_warning.is_empty(), "{}", app.key_warning);
            assert!(!app.rebinding);
            let on_disk: State = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert_eq!(on_disk.shortcuts.keys[slot], format!("Alt+{}", key.name()));
        }
        state.shortcuts.alt_numbers();
        assert_eq!(app.state.shortcuts, state.shortcuts);
        app.shortcuts.keys[1] = "Alt+1".into();
        app.apply_keys();
        assert!(app.key_warning.contains("重复"));
        assert_eq!(app.shortcuts, state.shortcuts);
        app.record(Some(0));
        let raw = RawInput {
            focused: false,
            ..Default::default()
        };
        let _ = ctx.run(raw, |c| app.update_recording(c));
        assert!(app.recording.is_none());
        assert_eq!(app.shortcuts, state.shortcuts);
        drop(app);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir.join("plugins")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
