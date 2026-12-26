use crate::{app::*, plugins::Plugin};
use eframe::egui::{self as eg, *};
use std::process::Command;
const BG: Color32 = Color32::from_rgb(244, 247, 251);
const INK: Color32 = Color32::from_rgb(27, 40, 65);
const MUTED: Color32 = Color32::from_rgb(92, 108, 134);
const ACCENT: Color32 = Color32::from_rgb(47, 89, 220);
const LIGHT: Color32 = Color32::from_rgb(231, 238, 255);
const EDGE: Color32 = Color32::from_rgb(222, 230, 241);
const GREEN: Color32 = Color32::from_rgb(11, 129, 103);
const RED: Color32 = Color32::from_rgb(186, 59, 49);
const WHITE: Color32 = Color32::WHITE;

pub fn theme(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    if let Ok(data) = std::fs::read(r"C:\Windows\Fonts\msyh.ttc") {
        fonts
            .font_data
            .insert("yahei".into(), FontData::from_owned(data).into());
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .push("yahei".into());
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(Theme::Light);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(8., 7.);
        s.spacing.button_padding = vec2(10., 5.);
        s.spacing.interact_size.y = 30.;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        s.visuals.override_text_color = Some(INK);
        s.visuals.selection.bg_fill = Color32::from_rgb(191, 212, 255);
        s.visuals.selection.stroke = Stroke::new(1_f32, ACCENT);
        s.visuals.widgets.inactive.weak_bg_fill = BG;
        s.visuals.widgets.inactive.bg_stroke = Stroke::new(1_f32, EDGE);
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, EDGE);
        s.visuals.widgets.hovered.weak_bg_fill = LIGHT;
        s.visuals.widgets.hovered.bg_stroke = Stroke::new(1_f32, ACCENT);
        s.visuals.extreme_bg_color = BG;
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
fn card() -> Frame {
    Frame::new()
        .fill(WHITE)
        .stroke(Stroke::new(1_f32, EDGE))
        .corner_radius(14)
        .inner_margin(16)
}
fn btn(ui: &mut Ui, t: &str) -> Response {
    ui.add(
        Button::new(txt(t, 14., MUTED))
            .stroke(Stroke::NONE)
            .corner_radius(7),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}
fn primary(ui: &mut Ui, t: &str) -> bool {
    ui.add(
        Button::new(txt(t, 15., WHITE).strong())
            .fill(ACCENT)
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
    ui.label(txt(t, 16., INK).strong());
}
fn small(ui: &mut Ui, t: impl Into<String>) {
    ui.label(txt(t, 13., MUTED));
}

impl App {
    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(34., 34.), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 10, ACCENT);
            p.text(
                r.center() + vec2(-1., -1.),
                Align2::CENTER_CENTER,
                "P",
                FontId::proportional(26.),
                WHITE,
            );
            p.circle_filled(
                r.right_bottom() - vec2(8., 8.),
                2.6,
                Color32::from_rgb(123, 255, 213),
            );
            ui.label(txt("Pot", 23., INK).strong());
            ui.add_space(14.);
            for (i, t) in ["翻译", "历史", "服务"].iter().enumerate() {
                let active = self.current == i;
                let b = Button::new(txt(*t, 15., if active { ACCENT } else { MUTED }))
                    .fill(if active { LIGHT } else { WHITE })
                    .min_size(vec2(66., 34.))
                    .corner_radius(9);
                if ui
                    .add(b)
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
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
            if k == 0 {
                self.invalidate()
            }
            self.save();
        }
    }
    fn translate_page(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(txt("自动识别", 15., INK));
            ui.label(txt("→", 21., MUTED));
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
        let h = ((ui.available_height() - 248.) * 0.45).max(98.);
        card().show(ui, |ui| {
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
                    if btn(ui, "朗读").clicked() {
                        self.launch(2, self.input.clone())
                    }
                    if btn(ui, "识别截图")
                        .on_hover_text("先按 Win + Shift + S 截图，或拖入图片")
                        .clicked()
                    {
                        self.launch(1, String::new())
                    }
                    if btn(ui, "粘贴").clicked() {
                        match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                            Ok(s) => {
                                self.invalidate();
                                self.input = s
                            }
                            Err(_) => self.note("剪贴板中没有文字", true),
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
                        .font(FontId::proportional(19.));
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
            ui.label(txt(route, 13., MUTED));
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
                    small(ui, "Ctrl + Enter");
                }
            });
        });
        let out_h = (ui.available_height() - 71.).max(100.);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                title(ui, "译文");
                if !self.result_caption.is_empty() {
                    small(ui, &self.result_caption)
                }
                right(ui, |ui| {
                    if btn(ui, "复制译文").clicked() && !self.output.is_empty() {
                        self.ctx.copy_text(self.output.clone());
                        self.note("已复制译文", false)
                    }
                    if btn(ui, "朗读").clicked() {
                        self.launch(2, self.output.clone())
                    }
                });
            });
            ScrollArea::vertical()
                .id_salt("out")
                .max_height(out_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if self.output.is_empty() {
                        ui.label(txt(
                            if self.working == Some(0) {
                                "正在等待翻译服务…"
                            } else {
                                "译文将显示在这里"
                            },
                            17.,
                            MUTED,
                        ));
                    } else {
                        ui.add(
                            Label::new(txt(&self.output, 19., INK))
                                .wrap()
                                .selectable(true),
                        );
                    }
                });
        });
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
                card().show(ui, |ui| {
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
                    ui.add(Label::new(txt(&r.source, 14., MUTED)).truncate());
                    ui.add(Label::new(txt(&r.result, 16., INK)).wrap().selectable(true));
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
    fn services_page(&mut self, ui: &mut Ui) {
        if self.draft.is_some() {
            self.edit_service(ui);
            return;
        }
        card().show(ui, |ui| {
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
            if ui
                .checkbox(
                    &mut self.state.auto,
                    "划词或剪贴板快捷键唤起时，自动提交给所选翻译服务",
                )
                .changed()
            {
                self.save()
            }
            if ui
                .checkbox(&mut self.state.remember, "在本机保存最近 100 条翻译记录")
                .changed()
            {
                self.save()
            }
        });
        card().show(ui,|ui|{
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
            for msg in &self.warnings{ui.label(txt(msg,13.,RED));}
        });
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, "全局快捷键");
            small(
                ui,
                "Ctrl + Alt + Q   划词      /      Ctrl + Alt + V   剪贴板文字",
            );
            small(
                ui,
                "Ctrl + Alt + W   输入      /      Ctrl + Alt + O   识别剪贴板图片",
            );
            small(
                ui,
                "Esc   最小化待命      /      Win + Shift + S   系统截图",
            );
            if !self.key_warning.is_empty() {
                ui.label(txt(&self.key_warning, 13., RED));
            }
        });
    }
    fn edit_service(&mut self, ui: &mut Ui) {
        let mut p = self.draft.take().unwrap();
        let mut keep = true;
        card().show(ui, |ui| {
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
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.receive();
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
                    } else {
                        ctx.send_viewport_cmd(ViewportCommand::Close)
                    }
                }
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, eg::Key::Enter)) && self.current == 0 {
            self.translate()
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, eg::Key::Escape)) {
            if self.draft.is_some() {
                self.draft = None
            } else if self.current != 0 {
                self.current = 0
            } else {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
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
        TopBottomPanel::top("header")
            .exact_height(62.)
            .frame(
                Frame::new()
                    .fill(WHITE)
                    .inner_margin(Margin::symmetric(20, 0)),
            )
            .show(ctx, |ui| self.header(ui));
        TopBottomPanel::bottom("status")
            .frame(
                Frame::new()
                    .fill(BG)
                    .inner_margin(Margin::symmetric(22, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let color = if self.failure {
                        RED
                    } else if self.working.is_some() {
                        ACCENT
                    } else {
                        GREEN
                    };
                    let (r, _) = ui.allocate_exact_size(vec2(8., 8.), Sense::hover());
                    ui.painter().circle_filled(r.center(), 4., color);
                    ui.add(
                        Label::new(txt(
                            &self.status,
                            13.,
                            if self.failure { RED } else { MUTED },
                        ))
                        .wrap(),
                    );
                    if ui.available_width() > 160. {
                        right(ui, |ui| small(ui, "Ctrl + Alt + Q   划词"))
                    }
                });
            });
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(BG)
                    .inner_margin(Margin::symmetric(20, 14)),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .id_salt(("page", self.current))
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.current {
                        0 => self.translate_page(ui),
                        1 => self.history_page(ui),
                        _ => self.services_page(ui),
                    });
            });
    }
}
