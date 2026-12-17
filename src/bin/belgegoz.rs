// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! BelgeGöz arayüzü.
//! Tasarım: gri bir masa üzerinde beyaz belge kâğıdı; solda aranabilir belge listesi.
//! Ekrandaki sayfa, PDF ile aynı çizim komutlarından üretilir.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use belge::model::Invoice;
use belge::pdf::Op;
use belge::{convert, desktop, fmt, parser, pdf};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

const TITLE: &str = "BelgeGöz";
const DESK: Color32 = Color32::from_rgb(0xd9, 0xdd, 0xe2);
const PANEL: Color32 = Color32::from_rgb(0xf5, 0xf6, 0xf8);
const INK: Color32 = Color32::from_rgb(0x1b, 0x24, 0x30);
const MUTED: Color32 = Color32::from_rgb(0x64, 0x6e, 0x7c);
const RULE: Color32 = Color32::from_rgb(0xd3, 0xd7, 0xdd);
/// GİB amblemindeki kırmızı: seçim ve ana eylem rengi.
const ACCENT: Color32 = Color32::from_rgb(0xb3, 0x17, 0x1f);
const ROW_H: f32 = 62.0;
const PROJECT_URL: &str = env!("CARGO_PKG_REPOSITORY");

/// Klasördeki (alt klasörler dahil) tüm .xml dosyaları.
fn scan(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let Ok(kind) = e.file_type() else { continue };
        let p = e.path();
        if kind.is_dir() && depth > 0 {
            scan(&p, depth - 1, out);
        } else if !kind.is_dir() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml")) {
            out.push(p);
        }
    }
}

/// Türkçe kurallarına uygun küçük harf (arama için).
fn fold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'İ' => 'i',
            'I' => 'ı',
            o => o,
        })
        .collect::<String>()
        .to_lowercase()
}

struct Doc {
    path: PathBuf,
    inv: Result<Invoice, String>,
    /// Aranabilir metin.
    key: String,
}

impl Doc {
    fn load(path: PathBuf) -> Self {
        let inv = convert::load(&path);
        let mut key = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Ok(i) = &inv {
            for s in [
                &i.id,
                i.supplier.display_name(),
                i.customer.display_name(),
                &fmt::fmt_date(&i.issue_date),
                &fmt::fmt_money(&i.totals.payable),
            ] {
                key.push(' ');
                key.push_str(s);
            }
        }
        Self {
            path,
            inv,
            key: fold(&key),
        }
    }
}

#[derive(Default)]
struct App {
    docs: Vec<Doc>,
    sel: usize,
    search: String,
    /// None: sayfa genişliğe sığdırılır.
    zoom: Option<f32>,
    shown_zoom: f32,
    pages: Option<(usize, Vec<Vec<Op>>)>,
    textures: HashMap<usize, egui::TextureHandle>,
    /// egui yazı boyu ile PDF punto ölçüsü arasındaki oran.
    font_ratio: Option<f32>,
    scroll_to_sel: bool,
    msg: Option<(bool, String)>,
    print_dir: desktop::PrintDir,
    about: bool,
}

impl App {
    fn add(&mut self, inputs: Vec<PathBuf>) {
        let mut files = Vec::new();
        // Klasör taramasından gelenler: belge olmayan XML'ler sessizce atlanır.
        let mut from_folder = HashSet::new();
        for p in inputs {
            if p.is_dir() {
                let start = files.len();
                scan(&p, 5, &mut files);
                files[start..].sort();
                from_folder.extend(files[start..].iter().cloned());
            } else {
                files.push(p);
            }
        }
        let mut known: HashSet<PathBuf> = self.docs.iter().map(|d| d.path.clone()).collect();
        let first = self.docs.len();
        let mut skipped = 0;
        for f in files {
            if known.insert(f.clone()) {
                let doc = Doc::load(f);
                if from_folder.contains(&doc.path) && doc.inv.as_ref().is_err_and(|e| e == parser::NOT_A_DOCUMENT) {
                    skipped += 1;
                } else {
                    self.docs.push(doc);
                }
            }
        }
        let added = self.docs.len() - first;
        if added > 0 {
            self.sel = first;
            self.scroll_to_sel = true;
            self.search.clear();
            let note = if skipped > 0 {
                format!(", belge olmayan {skipped} XML atlandı")
            } else {
                String::new()
            };
            self.msg = Some((true, format!("{added} belge eklendi{note}")));
        } else {
            self.msg = Some((false, "Eklenecek yeni XML dosyası bulunamadı".into()));
        }
    }

    fn pick_folder(&mut self) {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.add(vec![dir]);
        }
    }

    fn pick_files(&mut self) {
        if let Some(f) = rfd::FileDialog::new()
            .add_filter("Belge XML", &["xml", "XML"])
            .pick_files()
        {
            self.add(f);
        }
    }

    fn current(&self) -> Option<(&Doc, &Invoice)> {
        let d = self.docs.get(self.sel)?;
        d.inv.as_ref().ok().map(|i| (d, i))
    }

    fn save_pdf(&mut self) {
        let Some((d, inv)) = self.current() else { return };
        let default = d.path.with_extension("pdf");
        let mut dlg = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(
            default
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        );
        if let Some(p) = default.parent().filter(|p| !p.as_os_str().is_empty()) {
            dlg = dlg.set_directory(p);
        }
        if let Some(out) = dlg.save_file() {
            self.msg = Some(match convert::write_pdf(inv, &out) {
                Ok(()) => (true, format!("PDF kaydedildi: {}", out.display())),
                Err(e) => (false, e),
            });
        }
    }

    /// Listedeki tüm belgeleri seçilen klasöre PDF olarak kaydeder.
    fn save_all(&mut self) {
        let Some(dir) = rfd::FileDialog::new()
            .set_title("PDF'lerin kaydedileceği klasör")
            .pick_folder()
        else {
            return;
        };
        let (mut ok, mut failed) = (0, 0);
        for d in &self.docs {
            let Ok(inv) = &d.inv else {
                failed += 1;
                continue;
            };
            let stem = d
                .path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "belge".into());
            // Aynı adlı dosyalar ve mevcut PDF'ler üzerine yazılmasın.
            match convert::write_new_pdf(inv, &dir.join(format!("{stem}.pdf"))) {
                Ok(_) => ok += 1,
                Err(_) => failed += 1,
            }
        }
        self.msg = Some((failed == 0, format!("{ok} PDF kaydedildi, {failed} belge atlandı")));
    }

    /// Geçici PDF üretip sistem görüntüleyicisinde açar; oradan yazdırılır.
    fn print(&mut self) {
        let Some(d) = self.docs.get(self.sel) else { return };
        let Ok(inv) = &d.inv else { return };
        let stem = d
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "belge".into());
        let result = self
            .print_dir
            .file(&stem)
            .map_err(|e| format!("geçici klasör oluşturulamadı: {e}"))
            .and_then(|tmp| {
                convert::write_pdf(inv, &tmp)?;
                desktop::open_file(&tmp).map_err(|e| format!("PDF açılamadı: {e}"))
            });
        self.msg = Some(match result {
            Ok(()) => (true, "PDF açıldı. Yazdırmak için Ctrl+P kullanın.".into()),
            Err(e) => (false, e),
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let open = egui::Button::new(RichText::new("Klasör aç").color(Color32::WHITE)).fill(ACCENT);
            if ui.add(open).clicked() {
                self.pick_folder();
            }
            if ui.button("Dosya aç").clicked() {
                self.pick_files();
            }
            if ui
                .add_enabled(!self.docs.is_empty(), egui::Button::new("Listeyi temizle"))
                .clicked()
            {
                self.docs.clear();
                self.pages = None;
                self.sel = 0;
                self.msg = None;
            }
            ui.separator();
            if ui.button("−").on_hover_text("Uzaklaştır").clicked() {
                self.zoom = Some((self.shown_zoom / 1.2).max(0.4));
            }
            ui.add_sized(
                [46.0, 20.0],
                egui::Label::new(format!("%{:.0}", self.shown_zoom * 100.0)),
            );
            if ui.button("+").on_hover_text("Yakınlaştır").clicked() {
                self.zoom = Some((self.shown_zoom * 1.2).min(4.0));
            }
            if ui.button("Sığdır").clicked() {
                self.zoom = None;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let has = self.current().is_some();
                if ui.add_enabled(has, egui::Button::new("Yazdır")).clicked() {
                    self.print();
                }
                if ui.add_enabled(has, egui::Button::new("PDF kaydet")).clicked() {
                    self.save_pdf();
                }
                if ui
                    .add_enabled(self.docs.len() > 1, egui::Button::new("Tümünü PDF kaydet"))
                    .clicked()
                {
                    self.save_all();
                }
            });
        });
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Ara: unvan, numara, tarih, tutar")
                .desired_width(f32::INFINITY),
        );
        let q = fold(self.search.trim());
        let shown: Vec<usize> = (0..self.docs.len())
            .filter(|&i| self.docs[i].key.contains(&q))
            .collect();
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!("{} / {} belge", shown.len(), self.docs.len()))
                .small()
                .color(MUTED),
        );
        ui.add_space(4.0);

        // Yukarı / aşağı oklarıyla gezinme
        if !ui.ctx().egui_wants_keyboard_input() && !shown.is_empty() {
            let (up, down) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
            if up || down {
                let pos = shown.iter().position(|&i| i == self.sel).unwrap_or(0);
                let next = if up {
                    pos.saturating_sub(1)
                } else {
                    (pos + 1).min(shown.len() - 1)
                };
                self.sel = shown[next];
                self.scroll_to_sel = true;
            }
        }

        ui.spacing_mut().item_spacing.y = 0.0;
        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if std::mem::take(&mut self.scroll_to_sel)
            && let Some(pos) = shown.iter().position(|&i| i == self.sel)
        {
            area = area.vertical_scroll_offset((pos as f32 * ROW_H - ui.available_height() / 2.0).max(0.0));
        }
        area.show_rows(ui, ROW_H, shown.len(), |ui, range| {
            for &i in &shown[range] {
                if row(ui, &self.docs[i], self.sel == i).clicked() {
                    self.sel = i;
                }
            }
        });
    }

    /// Sürüm, lisans ve proje sayfası.
    fn about_window(&mut self, ui: &mut egui::Ui) {
        if !self.about {
            return;
        }
        let frame = egui::Frame::popup(ui.style()).inner_margin(20);
        let modal = egui::Modal::new(egui::Id::unique("about"))
            .frame(frame)
            .show(ui.ctx(), |ui| {
                ui.set_width(400.0);
                ui.label(RichText::new(format!("{TITLE} {}", env!("CARGO_PKG_VERSION"))).size(20.0));
                ui.label(RichText::new("Telif hakkı © 2026 dinler03").color(MUTED));
                ui.add_space(6.0);
                ui.label(
                    "Özgür yazılımdır; GPL-3.0 veya sonraki bir sürümünün koşullarıyla kullanabilir, \
                 paylaşabilir ve değiştirebilirsiniz. Hiçbir garanti verilmez.",
                );
                ui.add_space(6.0);
                ui.label("Kaynak kod, lisans metinleri ve yeni sürümler:");
                ui.label(RichText::new(PROJECT_URL.trim_start_matches("https://")).color(ACCENT));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let open =
                        egui::Button::new(RichText::new("Proje sayfasını aç").color(Color32::WHITE)).fill(ACCENT);
                    if ui.add(open).clicked() {
                        if let Err(e) = desktop::open_url(PROJECT_URL) {
                            self.msg = Some((false, format!("Tarayıcı açılamadı: {e}")));
                        }
                        ui.close();
                    }
                    if ui.button("Kapat").clicked() {
                        ui.close();
                    }
                });
            });
        self.about = !modal.should_close();
    }

    fn page_view(&mut self, ui: &mut egui::Ui) {
        let Some(doc) = self.docs.get(self.sel) else {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.3);
                ui.label(
                    RichText::new("Belgelerinizin bulunduğu klasörü açın")
                        .size(20.0)
                        .color(INK),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("e-Fatura, e-Arşiv, e-İrsaliye ve e-Müstahsil XML dosyaları listelenir.")
                        .color(MUTED),
                );
                ui.label(
                    RichText::new("Klasörü ya da dosyaları pencereye sürükleyip de bırakabilirsiniz.").color(MUTED),
                );
                ui.add_space(14.0);
                let b = egui::Button::new(RichText::new("Klasör aç").color(Color32::WHITE))
                    .fill(ACCENT)
                    .min_size(Vec2::new(160.0, 36.0));
                if ui.add(b).clicked() {
                    self.pick_folder();
                }
                ui.add_space(8.0);
                let b = egui::Button::new("Hakkında").min_size(Vec2::new(160.0, 36.0));
                if ui.add(b).clicked() {
                    self.about = true;
                }
            });
            return;
        };
        let inv = match &doc.inv {
            Ok(i) => i,
            Err(e) => {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Bu dosya açılamadı").size(18.0).color(ACCENT));
                    ui.label(RichText::new(e).color(INK));
                    ui.label(RichText::new(doc.path.display().to_string()).small().color(MUTED));
                });
                return;
            }
        };
        if self.pages.as_ref().is_none_or(|(i, _)| *i != self.sel) {
            match pdf::layout(inv) {
                Ok(p) => self.pages = Some((self.sel, p)),
                Err(e) => {
                    ui.colored_label(ACCENT, e);
                    return;
                }
            }
        }

        let delta = ui.input(|i| i.zoom_delta());
        if delta != 1.0 {
            self.zoom = Some((self.shown_zoom * delta).clamp(0.4, 4.0));
        }
        let zoom = self
            .zoom
            .unwrap_or(((ui.available_width() - 48.0) / pdf::PW).clamp(0.4, 1.7));
        self.shown_zoom = zoom;

        let ratio = *self.font_ratio.get_or_insert_with(|| font_ratio(ui));
        let Some((_, pages)) = &self.pages else { return };
        let textures = &mut self.textures;
        egui::ScrollArea::both()
            .id_salt(self.sel)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let size = Vec2::new(pdf::PW, pdf::PH) * zoom;
                let width = ui.available_width().max(size.x + 32.0);
                for ops in pages {
                    ui.add_space(16.0);
                    let (area, _) = ui.allocate_exact_size(Vec2::new(width, size.y), Sense::hover());
                    let page = Rect::from_min_size(Pos2::new(area.center().x - size.x / 2.0, area.top()), size);
                    if ui.is_rect_visible(page) {
                        paint_page(ui, page, ops, zoom, ratio, textures);
                    }
                }
                ui.add_space(16.0);
            });
    }
}

/// Liste satırı: gönderen, alıcı, numara ve sağda tarih / tutar.
fn row(ui: &mut egui::Ui, d: &Doc, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::click());
    let p = ui.painter_at(rect);
    if selected {
        p.rect_filled(rect, CornerRadius::ZERO, Color32::WHITE);
        p.rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
            CornerRadius::ZERO,
            ACCENT,
        );
    } else if resp.hovered() {
        p.rect_filled(rect, CornerRadius::ZERO, Color32::from_rgb(0xea, 0xec, 0xef));
    }
    p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, RULE));

    let (l, r, top) = (rect.left() + 11.0, rect.right() - 8.0, rect.top() + 7.0);
    let line = |text: &str, size: f32, bold: bool, color: Color32, max: f32| {
        let family = if bold {
            FontFamily::Name("bold".into())
        } else {
            FontFamily::Proportional
        };
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), FontId::new(size, family), color);
        job.wrap.max_width = max;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        ui.painter().layout_job(job)
    };
    let name = d
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match &d.inv {
        Ok(i) => {
            let amount = fmt::money(&i.totals.payable, &i.currency);
            let amount = line(&amount, 12.5, true, INK, 130.0);
            let date = line(&fmt::fmt_date(&i.issue_date), 11.5, false, MUTED, 90.0);
            let left_max = (r - l - amount.size().x.max(date.size().x) - 8.0).max(60.0);
            p.galley(
                Pos2::new(l, top),
                line(i.supplier.display_name(), 13.0, true, INK, left_max),
                INK,
            );
            p.galley(
                Pos2::new(l, top + 17.0),
                line(i.customer.display_name(), 12.0, false, INK, left_max),
                INK,
            );
            p.galley(
                Pos2::new(l, top + 34.0),
                line(&i.id, 11.5, false, MUTED, left_max),
                MUTED,
            );
            p.galley(Pos2::new(r - date.size().x, top + 1.0), date, MUTED);
            p.galley(Pos2::new(r - amount.size().x, top + 33.0), amount, INK);
        }
        Err(_) => {
            p.galley(Pos2::new(l, top + 6.0), line(&name, 13.0, true, ACCENT, r - l), ACCENT);
            p.text(
                Pos2::new(l, top + 27.0),
                Align2::LEFT_TOP,
                "Okunamadı",
                FontId::proportional(12.0),
                MUTED,
            );
        }
    }
    resp.on_hover_text(name)
}

fn font_ratio(ui: &egui::Ui) -> f32 {
    const SAMPLE: &str = "Mal Hizmet Toplam Tutarı 0123456789";
    let Ok(face) = ttf_parser::Face::parse(pdf::REGULAR, 0) else {
        return 1.0;
    };
    let pdf_width: f32 = SAMPLE
        .chars()
        .map(|c| face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g)).unwrap_or(0) as f32)
        .sum::<f32>()
        / face.units_per_em() as f32
        * 100.0;
    let egui_width = ui
        .painter()
        .layout_no_wrap(SAMPLE.into(), FontId::proportional(100.0), INK)
        .size()
        .x;
    if egui_width > 0.0 { pdf_width / egui_width } else { 1.0 }
}

fn paint_page(
    ui: &egui::Ui,
    page: Rect,
    ops: &[Op],
    z: f32,
    ratio: f32,
    textures: &mut HashMap<usize, egui::TextureHandle>,
) {
    let shadow = egui::Shadow {
        offset: [0, 3],
        blur: 14,
        spread: 0,
        color: Color32::from_black_alpha(45),
    };
    ui.painter().add(shadow.as_shape(page, CornerRadius::ZERO));
    let p = ui.painter_at(page);
    p.rect_filled(page, CornerRadius::ZERO, Color32::WHITE);
    let at = |x: f32, y: f32| page.min + Vec2::new(x, y) * z;
    let rgb = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
    for op in ops {
        match op {
            Op::Text {
                x,
                y,
                size,
                bold,
                color,
                s,
            } => {
                let family = if *bold {
                    FontFamily::Name("bold".into())
                } else {
                    FontFamily::Proportional
                };
                let galley = p.layout_no_wrap(s.clone(), FontId::new(size * z * ratio, family), rgb(*color));
                // y taban çizgisidir; Liberation Sans yükseltisi 0,905 em.
                p.galley(at(*x, *y - size * 0.905), galley, rgb(*color));
            }
            Op::Rect {
                x,
                y,
                w,
                h,
                fill,
                stroke,
            } => {
                let r = Rect::from_min_size(at(*x, *y), Vec2::new(*w, *h) * z);
                if let Some(f) = fill {
                    p.rect_filled(r, CornerRadius::ZERO, rgb(*f));
                }
                if let Some((c, width)) = stroke {
                    p.rect_stroke(
                        r,
                        CornerRadius::ZERO,
                        Stroke::new((width * z).max(0.7), rgb(*c)),
                        StrokeKind::Middle,
                    );
                }
            }
            Op::Line {
                x1,
                y1,
                x2,
                y2,
                color,
                width,
            } => {
                p.line_segment(
                    [at(*x1, *y1), at(*x2, *y2)],
                    Stroke::new((width * z).max(0.7), rgb(*color)),
                );
            }
            Op::Image { x, y, w, h, data } => {
                let key = data.as_ptr() as usize;
                if let std::collections::hash_map::Entry::Vacant(e) = textures.entry(key) {
                    let Ok(img) = image::load_from_memory(data) else {
                        continue;
                    };
                    let img = img.to_rgba8();
                    let dims = [img.width() as usize, img.height() as usize];
                    let color = egui::ColorImage::from_rgba_unmultiplied(dims, img.as_raw());
                    e.insert(ui.ctx().load_texture("logo", color, egui::TextureOptions::LINEAR));
                }
                let r = Rect::from_min_size(at(*x, *y), Vec2::new(*w, *h) * z);
                let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                p.image(textures[&key].id(), r, uv, Color32::WHITE);
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, root: &mut egui::Ui, _: &mut eframe::Frame) {
        let dropped: Vec<PathBuf> = root
            .ctx()
            .input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty() {
            self.add(dropped);
        }

        let bar = egui::Frame::new().fill(PANEL).inner_margin(10);
        egui::Panel::top("bar").frame(bar).show(root, |ui| self.toolbar(ui));
        if let Some((ok, m)) = self.msg.clone() {
            let status = egui::Frame::new().fill(PANEL).inner_margin(6);
            egui::Panel::bottom("status").frame(status).show(root, |ui| {
                ui.label(RichText::new(m).small().color(if ok { MUTED } else { ACCENT }));
            });
        }
        if !self.docs.is_empty() {
            let side = egui::Frame::new().fill(PANEL).inner_margin(8);
            egui::Panel::left("files")
                .frame(side)
                .default_size(330.0)
                .show(root, |ui| {
                    egui::Panel::bottom("about-bar")
                        .frame(egui::Frame::new().inner_margin(egui::Margin {
                            top: 8,
                            ..Default::default()
                        }))
                        .show(ui, |ui| {
                            let size = Vec2::new(ui.available_width(), 34.0);
                            if ui.add_sized(size, egui::Button::new("Hakkında")).clicked() {
                                self.about = true;
                            }
                        });
                    self.list(ui);
                });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(DESK))
            .show(root, |ui| self.page_view(ui));
        self.about_window(root);
    }

    /// Kapanışta yazdırma için üretilen PDF'leri siler.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.print_dir = Default::default();
    }
}

fn setup(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, data) in [("lib", pdf::REGULAR), ("lib-bold", pdf::BOLD)] {
        fonts
            .font_data
            .insert(name.into(), std::sync::Arc::new(egui::FontData::from_static(data)));
    }
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.entry(fam).or_default().insert(0, "lib".into());
    }
    let mut bold = vec!["lib-bold".to_string()];
    bold.extend(
        fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default(),
    );
    fonts.families.insert(FontFamily::Name("bold".into()), bold);
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|s| {
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.visuals.override_text_color = Some(INK);
        s.visuals.selection.bg_fill = Color32::from_rgb(0xf3, 0xd0, 0xd2);
        s.visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    });
}

fn icon() -> egui::IconData {
    image::load_from_memory(include_bytes!("../../assets/icon/icon.png"))
        .map(|i| {
            let i = i.to_rgba8();
            egui::IconData {
                width: i.width(),
                height: i.height(),
                rgba: i.into_raw(),
            }
        })
        .unwrap_or_default()
}

fn main() -> eframe::Result<()> {
    desktop::remove_stale_print_dirs(&std::env::temp_dir(), Duration::from_secs(24 * 60 * 60));
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_app_id("belgegoz")
            .with_icon(icon())
            .with_inner_size([1180.0, 780.0])
            .with_min_inner_size([760.0, 480.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        TITLE,
        opts,
        Box::new(|cc| {
            setup(&cc.egui_ctx);
            let mut app = App {
                shown_zoom: 1.0,
                ..Default::default()
            };
            let args: Vec<PathBuf> = std::env::args_os()
                .skip(1)
                .map(PathBuf::from)
                .filter(|p| p.exists())
                .collect();
            if !args.is_empty() {
                app.add(args);
            }
            Ok(Box::new(app))
        }),
    )
}
