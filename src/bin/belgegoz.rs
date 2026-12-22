// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! BelgeGöz arayüzü.
//! Tasarım: gri bir masa üzerinde beyaz belge kâğıdı; solda aranabilir belge listesi.
//! Ekrandaki sayfa, PDF ile aynı çizim komutlarından üretilir.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use belge::list::{self, Direction, SortBy, fold};
use belge::model::Invoice;
use belge::pdf::Op;
use belge::{convert, desktop, fmt, parser, pdf};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

const TITLE: &str = "BelgeGöz";
const DESK: Color32 = Color32::from_rgb(0xd9, 0xdd, 0xe2);
const PANEL: Color32 = Color32::from_rgb(0xf5, 0xf6, 0xf8);
const INK: Color32 = Color32::from_rgb(0x1b, 0x24, 0x30);
const MUTED: Color32 = Color32::from_rgb(0x64, 0x6e, 0x7c);
const RULE: Color32 = Color32::from_rgb(0xd3, 0xd7, 0xdd);
/// GİB amblemindeki kırmızı: seçim ve ana eylem rengi.
const ACCENT: Color32 = Color32::from_rgb(0xb3, 0x17, 0x1f);
/// Başarılı işlem bildirimi.
const DONE: Color32 = Color32::from_rgb(0x14, 0x6c, 0x34);
const ROW_H: f32 = 62.0;
/// Mükellef ve alış / satış seçim kutularının genişlikleri.
const OWN_W: f32 = 190.0;
const DIRECTION_W: f32 = 100.0;
/// Üst çubuğun tek satıra sığdığı en küçük genişlik.
const TOOLBAR_W: f32 = 900.0;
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

/// Arka plandaki işin ilerlemesi ve iptal isteği.
#[derive(Default, Clone)]
struct Progress {
    done: Arc<AtomicUsize>,
    total: Arc<AtomicUsize>,
    cancel: Arc<AtomicBool>,
}

enum Outcome {
    Loaded {
        docs: Vec<Doc>,
        skipped: usize,
        /// Eski liste yenileriyle değiştirilecek.
        replace: bool,
    },
    Saved {
        ok: usize,
        failed: usize,
    },
    /// Tek PDF: yazılan yol ve belge sayıları, ya da hata.
    Merged(Result<(PathBuf, usize, usize), String>),
}

/// Dolu listeye yeni belge açılırken verilen karar.
#[derive(Clone, Copy)]
enum Choice {
    Replace,
    Append,
    Cancel,
}

struct Job {
    label: &'static str,
    progress: Progress,
    handle: JoinHandle<Outcome>,
}

/// Verilen dosya ve klasörlerdeki, listede olmayan belgeleri okur.
fn load_all(inputs: Vec<PathBuf>, mut known: HashSet<PathBuf>, progress: &Progress) -> (Vec<Doc>, usize) {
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
    progress.total.store(files.len(), Ordering::Relaxed);
    let (mut docs, mut skipped) = (Vec::new(), 0);
    for f in files {
        if progress.cancel.load(Ordering::Relaxed) {
            break;
        }
        if known.insert(f.clone()) {
            let doc = Doc::load(f);
            if from_folder.contains(&doc.path) && doc.inv.as_ref().is_err_and(|e| e == parser::NOT_A_DOCUMENT) {
                skipped += 1;
            } else {
                docs.push(doc);
            }
        }
        progress.done.fetch_add(1, Ordering::Relaxed);
    }
    (docs, skipped)
}

/// Belgeleri `dir` klasörüne PDF olarak yazar; `None` okunamamış belgedir.
fn save_into(dir: &Path, docs: Vec<Option<(PathBuf, Invoice)>>, progress: &Progress) -> Outcome {
    progress.total.store(docs.len(), Ordering::Relaxed);
    let (mut ok, mut failed) = (0, 0);
    for d in docs {
        if progress.cancel.load(Ordering::Relaxed) {
            break;
        }
        // Aynı adlı dosyalar ve mevcut PDF'ler üzerine yazılmasın.
        let written = d.is_some_and(|(path, inv)| {
            let stem = path
                .file_stem()
                .map_or_else(|| "belge".into(), |s| s.to_string_lossy().into_owned());
            convert::write_new_pdf(&inv, &dir.join(format!("{stem}.pdf"))).is_ok()
        });
        if written {
            ok += 1;
        } else {
            failed += 1;
        }
        progress.done.fetch_add(1, Ordering::Relaxed);
    }
    Outcome::Saved { ok, failed }
}

/// Belgeleri tek PDF'e yazar; `None` okunamamış belgedir.
fn merge_into(output: PathBuf, docs: Vec<Option<Invoice>>, progress: &Progress) -> Outcome {
    progress.total.store(docs.len(), Ordering::Relaxed);
    let skipped = docs.iter().filter(|d| d.is_none()).count();
    let count = docs.len() - skipped;
    let invoices = docs
        .iter()
        .take_while(|_| !progress.cancel.load(Ordering::Relaxed))
        .inspect(|_| {
            progress.done.fetch_add(1, Ordering::Relaxed);
        })
        .flatten();
    let result = pdf::render_all(invoices).and_then(|pdf| {
        // İptal edildiyse eksik belgeli dosya yazılmaz.
        if progress.cancel.load(Ordering::Relaxed) {
            return Err("iptal edildi".into());
        }
        convert::save_pdf(&pdf, &output)
    });
    Outcome::Merged(result.map(|()| (output, count, skipped)))
}

/// Görünen listeyi belirleyen seçimler.
type ViewKey = (String, Option<String>, Option<String>, Option<Direction>, SortBy, bool);

/// Alt toplam alanının yüksekliği: listeye en az iki satır bırakır.
fn totals_height(room: f32) -> f32 {
    (room - 2.0 * ROW_H - 30.0).clamp(40.0, 150.0)
}

#[derive(Default)]
struct App {
    docs: Vec<Doc>,
    /// Belgelerden türeyenler; `reindex` yeniler.
    parties: Vec<(String, String, usize)>,
    months: Vec<String>,
    shown: RefCell<Option<(ViewKey, Rc<[usize]>)>>,
    sel: usize,
    search: String,
    /// Seçili dönem ("2026-11"); None: hepsi.
    month: Option<String>,
    /// Mükellefin VKN/TCKN'si; alış ve satış buna göre ayrılır.
    own: Option<String>,
    /// Yalnız satışlar ya da alışlar; None: hepsi.
    direction: Option<Direction>,
    sort: SortBy,
    /// false: büyükten küçüğe (tarihte en yeni üstte).
    ascending: bool,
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
    job: Option<Job>,
    /// Açılmak istenen ama henüz yüklenmeyen dosyalar: iş sürüyor ya da soru yanıt bekliyor.
    pending: Vec<PathBuf>,
    about: bool,
}

impl App {
    fn invoices(&self) -> impl Iterator<Item = &Invoice> {
        self.docs.iter().filter_map(|d| d.inv.as_ref().ok())
    }

    /// Süzme değişince seçili belge listede yoksa görünen ilk belgeye geçer.
    fn reselect(&mut self) {
        let shown = self.visible();
        if !shown.contains(&self.sel)
            && let Some(&first) = shown.first()
        {
            self.sel = first;
        }
        self.scroll_to_sel = true;
    }

    fn start(&mut self, label: &'static str, work: impl FnOnce(&Progress) -> Outcome + Send + 'static) {
        let progress = Progress::default();
        let shared = progress.clone();
        self.job = Some(Job {
            label,
            progress,
            handle: std::thread::spawn(move || work(&shared)),
        });
    }

    /// Kullanıcının açtığı dosyalar; listede belge varsa önce ne yapılacağı sorulur.
    fn open(&mut self, inputs: Vec<PathBuf>) {
        self.pending.extend(inputs);
        self.load_pending();
    }

    /// Sorulacak bir şey yoksa bekleyenleri yükler.
    fn load_pending(&mut self) {
        if self.job.is_none() && self.docs.is_empty() && !self.pending.is_empty() {
            let inputs = std::mem::take(&mut self.pending);
            self.add(inputs);
        }
    }

    /// "Eklensin mi, temizlensin mi?" sorusu yanıt bekliyor mu?
    fn asking(&self) -> bool {
        self.job.is_none() && !self.docs.is_empty() && !self.pending.is_empty()
    }

    fn resolve(&mut self, choice: Choice) {
        let inputs = std::mem::take(&mut self.pending);
        match choice {
            Choice::Replace => self.load(inputs, true),
            Choice::Append => self.load(inputs, false),
            Choice::Cancel => {}
        }
    }

    /// Listeyi ve listeye bağlı seçimleri sıfırlar.
    fn clear(&mut self) {
        self.docs.clear();
        self.pages = None;
        self.sel = 0;
        self.month = None;
        self.own = None;
        self.direction = None;
        self.msg = None;
        self.reindex();
    }

    /// Belgeler değişince onlardan türeyen listeleri yeniler.
    fn reindex(&mut self) {
        self.parties = list::parties(self.invoices());
        let mut months: Vec<String> = self
            .invoices()
            .filter_map(|i| list::month_of(&i.issue_date).map(str::to_string))
            .collect();
        months.sort_unstable_by(|a, b| b.cmp(a));
        months.dedup();
        self.months = months;
        *self.shown.get_mut() = None;
    }

    /// Dosya ve klasörleri listeye ekler.
    fn add(&mut self, inputs: Vec<PathBuf>) {
        self.load(inputs, false);
    }

    /// Arka planda yükler; `replace` ise eski liste ancak yenisi gelince silinir.
    fn load(&mut self, inputs: Vec<PathBuf>, replace: bool) {
        let known = if replace {
            HashSet::new()
        } else {
            self.docs.iter().map(|d| d.path.clone()).collect()
        };
        self.msg = None;
        self.start("Yükleniyor", move |p| {
            let (docs, skipped) = load_all(inputs, known, p);
            Outcome::Loaded { docs, skipped, replace }
        });
    }

    /// Biten arka plan işinin sonucunu alır.
    fn poll(&mut self) {
        let Some(job) = self.job.take_if(|j| j.handle.is_finished()) else {
            return;
        };
        match job.handle.join() {
            Ok(Outcome::Loaded { docs, skipped, replace }) => {
                if !replace {
                    self.loaded(docs, skipped);
                } else if docs.iter().any(|d| d.inv.is_ok()) {
                    self.clear();
                    self.loaded(docs, skipped);
                } else {
                    let text = "Açılanlarda okunabilir belge yok; liste olduğu gibi kaldı";
                    self.msg = Some((false, text.into()));
                }
            }
            Ok(Outcome::Saved { ok, failed }) => {
                self.msg = Some((failed == 0, format!("{ok} PDF kaydedildi, {failed} belge atlandı")));
            }
            Ok(Outcome::Merged(Ok((path, count, skipped)))) => {
                let note = if skipped > 0 {
                    format!(", {skipped} belge atlandı")
                } else {
                    String::new()
                };
                let text = format!("{count} belge tek PDF olarak kaydedildi{note}: {}", path.display());
                self.msg = Some((skipped == 0, text));
            }
            Ok(Outcome::Merged(Err(e))) => self.msg = Some((false, e)),
            Err(_) => self.msg = Some((false, "İşlem beklenmedik biçimde durdu".into())),
        }
        self.load_pending();
    }

    fn loaded(&mut self, docs: Vec<Doc>, skipped: usize) {
        let first = self.docs.len();
        let added = docs.len();
        self.docs.extend(docs);
        self.reindex();
        if added > 0 {
            self.scroll_to_sel = true;
            self.search.clear();
            self.month = None;
            self.direction = None;
            if first == 0 {
                self.own = list::likely_own(self.invoices());
            } else if let Some(own) = &self.own
                && self.docs[first..]
                    .iter()
                    .any(|d| d.inv.as_ref().is_ok_and(|inv| !list::involves(inv, own)))
            {
                // Yeni belgeler süzülüp gözden kaybolmasın.
                self.own = None;
            }
            self.sel = self.visible().iter().copied().find(|&i| i >= first).unwrap_or(first);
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

    /// Aramaya ve süzmelere uyan belgeler, seçili sırayla; okunamayanlar sonda.
    fn visible(&self) -> Rc<[usize]> {
        let key = (
            self.search.clone(),
            self.month.clone(),
            self.own.clone(),
            self.direction,
            self.sort,
            self.ascending,
        );
        if let Some((last, shown)) = &*self.shown.borrow()
            && *last == key
        {
            return shown.clone();
        }
        let shown: Rc<[usize]> = self.filtered().into();
        *self.shown.borrow_mut() = Some((key, shown.clone()));
        shown
    }

    fn filtered(&self) -> Vec<usize> {
        let q = fold(self.search.trim());
        let mut shown: Vec<usize> = (0..self.docs.len())
            .filter(|&i| {
                let d = &self.docs[i];
                d.key.contains(&q)
                    && self.own.as_deref().is_none_or(|own| {
                        // Okunamayan dosyanın tarafı bilinmez; uyarı kaybolmasın diye kalır.
                        d.inv.as_ref().map_or(true, |inv| list::involves(inv, own))
                    })
                    && self.month.as_deref().is_none_or(|m| {
                        d.inv
                            .as_ref()
                            .is_ok_and(|inv| list::month_of(&inv.issue_date) == Some(m))
                    })
                    && self.direction.is_none_or(|wanted| {
                        let own = self.own.as_deref().unwrap_or_default();
                        d.inv
                            .as_ref()
                            .is_ok_and(|inv| list::direction(inv, own) == Some(wanted))
                    })
            })
            .collect();
        shown.sort_by(|&a, &b| match (&self.docs[a].inv, &self.docs[b].inv) {
            (Ok(x), Ok(y)) => {
                let order = list::compare(x, y, self.sort);
                if self.ascending { order } else { order.reverse() }
            }
            (x, y) => x.is_err().cmp(&y.is_err()),
        });
        shown
    }

    fn pick_folder(&mut self) {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.open(vec![dir]);
        }
    }

    fn pick_files(&mut self) {
        if let Some(f) = rfd::FileDialog::new()
            .add_filter("Belge XML", &["xml", "XML"])
            .pick_files()
        {
            self.open(f);
        }
    }

    /// Seçili belge; süzme onu gizliyorsa yoktur (ekrana gelmez, kaydedilmez).
    fn current(&self) -> Option<(&Doc, &Invoice)> {
        if !self.visible().contains(&self.sel) {
            return None;
        }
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

    /// Listede görünen belgeleri seçilen klasöre PDF olarak kaydeder.
    fn save_all(&mut self) {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title("PDF'lerin kaydedileceği klasör")
            .pick_folder()
        {
            self.export(dir);
        }
    }

    fn export(&mut self, dir: PathBuf) {
        let docs: Vec<_> = self
            .visible()
            .iter()
            .map(|&i| {
                let d = &self.docs[i];
                d.inv.as_ref().ok().map(|inv| (d.path.clone(), inv.clone()))
            })
            .collect();
        self.msg = None;
        self.start("PDF kaydediliyor", move |p| save_into(&dir, docs, p));
    }

    /// Listede görünen belgeleri, listedeki sırayla tek PDF yapar.
    fn save_merged(&mut self) {
        let mut dlg = rfd::FileDialog::new()
            .add_filter("PDF", &["pdf"])
            .set_file_name("belgeler.pdf");
        let first = self.visible().first().and_then(|&i| self.docs[i].path.parent());
        if let Some(dir) = first.filter(|p| !p.as_os_str().is_empty()) {
            dlg = dlg.set_directory(dir);
        }
        if let Some(out) = dlg.save_file() {
            self.merge(out);
        }
    }

    fn merge(&mut self, output: PathBuf) {
        let docs: Vec<_> = self
            .visible()
            .iter()
            .map(|&i| self.docs[i].inv.as_ref().ok().cloned())
            .collect();
        self.msg = None;
        self.start("Tek PDF hazırlanıyor", move |p| merge_into(output, docs, p));
    }

    /// Geçici PDF üretip sistem görüntüleyicisinde açar; oradan yazdırılır.
    fn print(&mut self) {
        if self.current().is_none() {
            return;
        }
        let d = &self.docs[self.sel];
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
        // Dar pencerede kaydetme düğmeleri ikinci satıra iner; üst üste binmez.
        let wide = ui.available_width() >= TOOLBAR_W;
        ui.horizontal(|ui| {
            let idle = self.job.is_none();
            let open = egui::Button::new(RichText::new("Klasör aç").color(Color32::WHITE)).fill(ACCENT);
            if ui.add_enabled(idle, open).clicked() {
                self.pick_folder();
            }
            if ui.add_enabled(idle, egui::Button::new("Dosya aç")).clicked() {
                self.pick_files();
            }
            if ui
                .add_enabled(idle && !self.docs.is_empty(), egui::Button::new("Listeyi temizle"))
                .clicked()
            {
                self.clear();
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
            if wide {
                self.save_buttons(ui);
            }
        });
        if !wide {
            ui.horizontal(|ui| self.save_buttons(ui));
        }
    }

    /// Kaydetme ve yazdırma düğmeleri, sağa yaslı.
    fn save_buttons(&mut self, ui: &mut egui::Ui) {
        let idle = self.job.is_none();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let has = self.current().is_some();
            if ui.add_enabled(has, egui::Button::new("Yazdır")).clicked() {
                self.print();
            }
            if ui.add_enabled(has, egui::Button::new("PDF kaydet")).clicked() {
                self.save_pdf();
            }
            let shown = self.visible().len();
            let label = if shown < self.docs.len() {
                format!("Görünenleri PDF kaydet ({shown}) ▼")
            } else {
                "Tümünü PDF kaydet ▼".into()
            };
            let enabled = idle && shown > 0 && self.docs.len() > 1;
            ui.add_enabled_ui(enabled, |ui| {
                ui.menu_button(label, |ui| {
                    if ui.button("Tek PDF dosyası").clicked() {
                        self.save_merged();
                        ui.close();
                    }
                    if ui.button("Her belge ayrı PDF").clicked() {
                        self.save_all();
                        ui.close();
                    }
                });
            });
        });
    }

    /// Arama kutusu, dönem ve sıralama seçimi.
    fn filters(&mut self, ui: &mut egui::Ui) {
        let search = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Ara: unvan, numara, tarih, tutar")
                .desired_width(f32::INFINITY),
        );
        if search.changed() {
            self.reselect();
        }
        let mut month = self.month.clone();
        let label = |m: &Option<String>| m.as_deref().map_or("Tüm dönemler".into(), list::month_label);
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("month")
                .width(130.0)
                .selected_text(label(&month))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut month, None, "Tüm dönemler");
                    for m in &self.months {
                        ui.selectable_value(&mut month, Some(m.clone()), list::month_label(m));
                    }
                });
            const SORTS: [(SortBy, &str); 4] = [
                (SortBy::Date, "Tarih"),
                (SortBy::Sender, "Gönderen"),
                (SortBy::Amount, "Tutar"),
                (SortBy::Number, "Belge no"),
            ];
            let before = self.sort;
            egui::ComboBox::from_id_salt("sort")
                .width(90.0)
                .selected_text(SORTS.iter().find(|x| x.0 == self.sort).map_or("", |x| x.1))
                .show_ui(ui, |ui| {
                    for (value, name) in SORTS {
                        ui.selectable_value(&mut self.sort, value, name);
                    }
                });
            let (arrow, hint) = if self.ascending {
                ("↑", "Küçükten büyüğe")
            } else {
                ("↓", "Büyükten küçüğe")
            };
            let flip = ui.button(arrow).on_hover_text(hint).clicked();
            if flip {
                self.ascending = !self.ascending;
            }
            self.scroll_to_sel |= flip || before != self.sort;
        });
        if month != self.month {
            self.month = month;
            self.reselect();
        }
        self.taxpayer(ui);
    }

    /// Mükellef ve alış / satış seçimi.
    fn taxpayer(&mut self, ui: &mut egui::Ui) {
        let parties = &self.parties;
        if parties.is_empty() {
            return;
        }
        let (mut own, mut direction) = (self.own.clone(), self.direction);
        ui.horizontal(|ui| {
            let selected = parties
                .iter()
                .find(|p| Some(&p.0) == own.as_ref())
                .map_or("Tüm mükellefler", |p| &p.1);
            // Kutu kendi alanına hapsedilir; uzun unvan yanındaki seçimi panelden itmesin.
            let width = if own.is_some() { OWN_W } else { OWN_W + DIRECTION_W };
            let width = width.min(ui.available_width());
            ui.allocate_ui(Vec2::new(width, ui.spacing().interact_size.y), |ui| {
                egui::ComboBox::from_id_salt("own")
                    .width(width)
                    .truncate()
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut own, None, "Tüm mükellefler");
                        for (id, name, count) in parties {
                            ui.selectable_value(&mut own, Some(id.clone()), format!("{name} · {count} belge"))
                                .on_hover_text(id);
                        }
                    });
            });
            if own.is_some() {
                const CHOICES: [(Option<Direction>, &str); 3] = [
                    (None, "Alış + satış"),
                    (Some(Direction::Sale), "Satış"),
                    (Some(Direction::Purchase), "Alış"),
                ];
                egui::ComboBox::from_id_salt("direction")
                    .width(DIRECTION_W)
                    .selected_text(CHOICES.iter().find(|c| c.0 == direction).map_or("", |c| c.1))
                    .show_ui(ui, |ui| {
                        for (value, name) in CHOICES {
                            ui.selectable_value(&mut direction, value, name);
                        }
                    });
            }
        });
        if own.is_none() {
            direction = None;
        }
        if own != self.own || direction != self.direction {
            (self.own, self.direction) = (own, direction);
            self.reselect();
        }
    }

    /// Ekranda görünen belgelerin alt toplamı.
    fn totals(&self, ui: &mut egui::Ui, shown: &[usize], height: f32) {
        let invoices = shown.iter().filter_map(|&i| self.docs[i].inv.as_ref().ok());
        let sum = list::summarize(invoices, self.own.as_deref());
        ui.label(
            RichText::new(format!("{} / {} belge", shown.len(), self.docs.len()))
                .small()
                .color(MUTED),
        );
        egui::ScrollArea::vertical()
            .id_salt("totals")
            // Kaydırma alanı alt panelde kendiliğinden büyümez.
            .min_scrolled_height(height)
            .max_height(height)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let bold = |t: String| RichText::new(t).font(FontId::new(12.5, FontFamily::Name("bold".into())));
                for s in &sum.sums {
                    ui.add_space(4.0);
                    let kind = match (s.direction, s.returns) {
                        (Some(Direction::Sale), false) => " satış",
                        (Some(Direction::Sale), true) => " satış iadesi",
                        (Some(Direction::Purchase), false) => " alış",
                        (Some(Direction::Purchase), true) => " alış iadesi",
                        (None, true) => " iade (ayrı)",
                        (None, false) => "",
                    };
                    ui.horizontal(|ui| {
                        ui.label(bold(format!("{}{kind} · {} belge", s.currency, s.count)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(bold(list::format_amount(s.payable)));
                        });
                    });
                    for (name, value) in [("Matrah", s.base), ("KDV", s.vat)] {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(name).size(13.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(list::format_amount(value)).size(13.0));
                            });
                        });
                    }
                }
                if sum.despatches > 0 {
                    let note = format!("{} irsaliye toplama katılmadı", sum.despatches);
                    ui.label(RichText::new(note).small().color(MUTED));
                }
                if sum.unreadable > 0 {
                    let note = format!("{} belgenin tutarı okunamadı, toplamda yok", sum.unreadable);
                    ui.label(RichText::new(note).small().color(ACCENT));
                }
            });
    }

    fn list(&mut self, ui: &mut egui::Ui, shown: &[usize]) {
        // Yukarı / aşağı oklarıyla gezinme
        let modal = self.about || self.asking();
        if !modal && !ui.ctx().egui_wants_keyboard_input() && !shown.is_empty() {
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

    /// Dolu listeye belge açılırken: eklensin mi, liste temizlensin mi?
    fn open_question(&mut self, ui: &mut egui::Ui) {
        if !self.asking() {
            return;
        }
        let mut choice = None;
        let frame = egui::Frame::popup(ui.style()).inner_margin(20);
        let modal = egui::Modal::new(egui::Id::unique("open-question"))
            .frame(frame)
            .show(ui.ctx(), |ui| {
                ui.set_width(400.0);
                ui.label(RichText::new("Önceki belgeler kalsın mı?").size(18.0));
                ui.add_space(6.0);
                ui.label(format!("Listede {} belge var.", self.docs.len()));
                ui.add_space(10.0);
                let wide = Vec2::new(ui.available_width(), 34.0);
                let replace =
                    egui::Button::new(RichText::new("Listeyi temizle, yalnız yenileri göster").color(Color32::WHITE))
                        .fill(ACCENT);
                if ui.add_sized(wide, replace).clicked() {
                    choice = Some(Choice::Replace);
                }
                if ui.add_sized(wide, egui::Button::new("Kalsın, yenileri ekle")).clicked() {
                    choice = Some(Choice::Append);
                }
                if ui.add_sized(wide, egui::Button::new("Vazgeç")).clicked() {
                    choice = Some(Choice::Cancel);
                }
            });
        // Esc ya da dışarı tıklamak vazgeçmektir.
        if let Some(choice) = choice.or(modal.should_close().then_some(Choice::Cancel)) {
            self.resolve(choice);
            ui.ctx().request_repaint();
        }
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
                if ui.add_enabled(self.job.is_none(), b).clicked() {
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
        if !self.visible().contains(&self.sel) {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.3);
                ui.label(RichText::new("Süzmeye uyan belge yok").size(20.0).color(INK));
            });
            return;
        }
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
            .id_salt(&doc.path)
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

/// Alttaki durum çubuğunun yazısı.
fn status_text(text: String, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(14.0, FontFamily::Name("bold".into())))
        .color(color)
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
            self.open(dropped);
        }
        self.poll();

        let bar = egui::Frame::new().fill(PANEL).inner_margin(10);
        egui::Panel::top("bar").frame(bar).show(root, |ui| self.toolbar(ui));
        let status = egui::Frame::new().fill(PANEL).inner_margin(6);
        if let Some(job) = &self.job {
            let done = job.progress.done.load(Ordering::Relaxed);
            let total = job.progress.total.load(Ordering::Relaxed);
            let text = format!("{}: {done} / {total}", job.label);
            egui::Panel::bottom("status").frame(status).show(root, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(status_text(text, INK));
                });
            });
            root.ctx().request_repaint_after(Duration::from_millis(100));
        } else if let Some((ok, m)) = self.msg.clone() {
            egui::Panel::bottom("status").frame(status).show(root, |ui| {
                ui.label(status_text(m, if ok { DONE } else { ACCENT }));
            });
        }
        if !self.docs.is_empty() {
            let side = egui::Frame::new().fill(PANEL).inner_margin(8);
            egui::Panel::left("files")
                .frame(side)
                .default_size(330.0)
                .show(root, |ui| {
                    egui::Panel::top("filters")
                        .frame(egui::Frame::new().inner_margin(egui::Margin {
                            bottom: 6,
                            ..Default::default()
                        }))
                        .show(ui, |ui| self.filters(ui));
                    let shown = self.visible();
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
                    let height = totals_height(ui.available_height());
                    egui::Panel::bottom("totals-bar")
                        .frame(egui::Frame::new().inner_margin(egui::Margin {
                            top: 6,
                            ..Default::default()
                        }))
                        .show(ui, |ui| self.totals(ui, &shown, height));
                    self.list(ui, &shown);
                });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(DESK))
            .show(root, |ui| self.page_view(ui));
        self.open_question(root);
        self.about_window(root);
    }

    /// Kapanışta yazdırma için üretilen PDF'leri siler.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Yazılmakta olan PDF yarım kalmasın diye iş durdurulup beklenir.
        if let Some(job) = self.job.take() {
            job.progress.cancel.store(true, Ordering::Relaxed);
            let _ = job.handle.join();
        }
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
                app.open(args);
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("samples")
    }

    /// Arka plandaki iş (ve sırada bekleyenler) bitene kadar bekler.
    fn finish(app: &mut App) {
        while app.job.is_some() {
            std::thread::sleep(Duration::from_millis(5));
            app.poll();
        }
    }

    #[test]
    fn opening_into_a_filled_list_asks_first() {
        let mut app = App::default();
        app.open(vec![samples().join("ornek-fatura.xml")]);
        // Liste boşken sorulacak bir şey yok; sonuçlar `poll` ile gelir.
        assert!(app.job.is_some() && app.docs.is_empty() && !app.asking());
        // Yükleme sürerken bırakılan dosya, iş bitince sorulur.
        app.open(vec![samples().join("ornek-irsaliye.xml")]);
        finish(&mut app);
        assert!(app.asking());
        assert_eq!(app.docs.len(), 1);

        app.resolve(Choice::Cancel);
        assert!(!app.asking() && app.job.is_none());
        assert_eq!(app.docs.len(), 1);

        app.open(vec![samples()]);
        app.resolve(Choice::Append);
        finish(&mut app);
        assert_eq!(app.docs.len(), 3, "aynı dosya iki kez eklenmemeli");

        app.open(vec![samples().join("ornek-mustahsil.xml")]);
        app.resolve(Choice::Replace);
        finish(&mut app);
        assert_eq!(app.docs.len(), 1);
        assert_eq!(app.docs[app.sel].path.file_stem().unwrap(), "ornek-mustahsil");
    }

    #[test]
    fn bulk_save_writes_only_the_shown_documents() {
        let out = std::env::temp_dir().join(format!("belgegoz-test-{}-toplu", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let mut app = App::default();
        app.add(vec![samples()]);
        finish(&mut app);
        app.search = "irsaliye".into();
        assert_eq!(app.visible().len(), 1);

        app.export(out.clone());
        finish(&mut app);

        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
        std::fs::remove_dir_all(out).unwrap();
    }

    /// (dosya adı, tarih, numara, gönderen, gönderen VKN, alıcı VKN, tutar, tür kodu)
    type Fixture = (
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    );

    const FIXTURES: [Fixture; 5] = [
        ("a", "2026-11-20", "AAA3", "Zeytin", "1", "2", "90.00", "SATIS"),
        ("b", "2026-11-05", "AAA1", "Çınar", "3", "1", "1000.00", "SATIS"),
        ("c", "2026-10-15", "AAA5", "Demir", "1", "4", "200.00", "SATIS"),
        ("d", "2026-10-01", "AAA2", "Ilgın", "5", "1", "30.00", "SATIS"),
        ("e", "2025-12-31", "AAA4", "İnci", "1", "6", "500.00", "IADE"),
    ];

    /// Kurgusal belgeleri ve okunamayan bir dosyayı yükler; mükellef "1".
    fn fixture_app(name: &str) -> (App, PathBuf) {
        let dir = std::env::temp_dir().join(format!("belgegoz-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (file, date, number, sender, from, to, amount, kind) in FIXTURES {
            let party = |role: &str, name: &str, id: &str| {
                format!(
                    "<Accounting{role}Party><Party><PartyIdentification><ID schemeID=\"VKN\">{id}</ID>\
                     </PartyIdentification><PartyName><Name>{name}</Name></PartyName></Party></Accounting{role}Party>"
                )
            };
            let xml = format!(
                "<Invoice xmlns=\"urn:oasis:names:specification:ubl:schema:xsd:Invoice-2\"><ID>{number}</ID>\
                 <IssueDate>{date}</IssueDate><InvoiceTypeCode>{kind}</InvoiceTypeCode>{}{}\
                 <LegalMonetaryTotal><PayableAmount currencyID=\"TRY\">{amount}</PayableAmount></LegalMonetaryTotal>\
                 </Invoice>",
                party("Supplier", sender, from),
                party("Customer", "Alıcı", to),
            );
            std::fs::write(dir.join(format!("{file}.xml")), xml).unwrap();
        }
        std::fs::write(dir.join("bozuk.xml"), "<x>").unwrap();
        let mut app = App::default();
        app.add(vec![dir.join("bozuk.xml"), dir.clone()]);
        finish(&mut app);
        (app, dir)
    }

    fn names(app: &App) -> String {
        app.visible()
            .iter()
            .map(|&i| app.docs[i].path.file_stem().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn every_sort_key_in_both_directions() {
        let (mut app, dir) = fixture_app("sirala");
        // Açılış: en yeni üstte, okunamayan sonda, ilk satır seçili.
        assert_eq!(names(&app), "a b c d e bozuk");
        assert_eq!(app.docs[app.sel].path.file_stem().unwrap(), "a");
        for (sort, ascending, expected) in [
            (SortBy::Date, true, "e d c b a bozuk"),
            (SortBy::Sender, true, "b c d e a bozuk"),
            (SortBy::Sender, false, "a e d c b bozuk"),
            (SortBy::Amount, true, "d a c e b bozuk"),
            (SortBy::Amount, false, "b e c a d bozuk"),
            (SortBy::Number, true, "b d a e c bozuk"),
            (SortBy::Number, false, "c e a d b bozuk"),
        ] {
            (app.sort, app.ascending) = (sort, ascending);
            assert_eq!(names(&app), expected);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn filters_combine_and_drive_totals_selection_and_export() {
        let (mut app, dir) = fixture_app("suz");
        assert_eq!(app.own.as_deref(), Some("1"));
        let totals = |app: &App| {
            let shown = app.visible();
            let invoices = shown.iter().filter_map(|&i| app.docs[i].inv.as_ref().ok());
            list::summarize(invoices, app.own.as_deref())
                .sums
                .iter()
                .map(|s| (s.direction, s.returns, s.count, s.payable / 1_000_000))
                .collect::<Vec<_>>()
        };
        use Direction::{Purchase, Sale};
        assert_eq!(
            totals(&app),
            [
                (Some(Sale), false, 2, 290),
                (Some(Purchase), false, 2, 1030),
                (Some(Purchase), true, 1, 500)
            ]
        );

        app.month = Some("2026-10".into());
        app.reselect();
        assert_eq!(names(&app), "c d");
        assert_eq!(
            app.docs[app.sel].path.file_stem().unwrap(),
            "c",
            "seçim görünen belgeye geçmeli"
        );
        assert_eq!(
            totals(&app),
            [(Some(Sale), false, 1, 200), (Some(Purchase), false, 1, 30)]
        );

        app.direction = Some(Purchase);
        app.reselect();
        assert_eq!(names(&app), "d");
        assert_eq!(app.docs[app.sel].path.file_stem().unwrap(), "d");

        let out = dir.join("cikti");
        app.export(out.clone());
        finish(&mut app);
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);

        // Türkçe küçük/büyük harf, numara, tarih ve tutar araması.
        (app.month, app.direction) = (None, None);
        for (query, expected) in [
            ("inci", "e"),
            ("ILGIN", "d"),
            ("aaa5", "c"),
            ("31-12-2025", "e"),
            ("1.000,00", "b"),
            ("yok", ""),
        ] {
            app.search = query.into();
            app.reselect();
            assert_eq!(names(&app), expected, "{query}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn choosing_a_taxpayer_shows_only_their_documents() {
        let (mut app, dir) = fixture_app("mukellef");
        app.own = Some("3".into());
        app.reselect();
        // Okunamayan dosya gözden kaçmasın diye listede kalır.
        assert_eq!(names(&app), "b bozuk");
        assert_eq!(app.docs[app.sel].path.file_stem().unwrap(), "b");
        app.own = None;
        assert_eq!(names(&app), "a b c d e bozuk");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn merged_save_puts_the_shown_documents_into_one_pdf() {
        let (mut app, dir) = fixture_app("tek");
        let out = dir.join("tek.pdf");
        let pages = |path: &Path| {
            let pdf = std::fs::read(path).unwrap();
            pdf.windows(11)
                .filter(|w| w.starts_with(b"/Type/Page") && w[10] != b's')
                .count()
        };
        app.month = Some("2026-10".into());
        app.merge(out.clone());
        finish(&mut app);
        assert_eq!(pages(&out), 2);
        let (ok, msg) = app.msg.clone().unwrap();
        assert!(ok && msg.starts_with("2 belge tek PDF olarak kaydedildi"), "{msg}");

        // Süzme yokken hepsi; okunamayan dosya atlanır ve bildirilir.
        app.month = None;
        app.merge(out.clone());
        finish(&mut app);
        assert_eq!(pages(&out), 5);
        let (ok, msg) = app.msg.clone().unwrap();
        assert!(!ok && msg.contains("1 belge atlandı"), "{msg}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_empty_result_leaves_nothing_to_save_or_print() {
        let (mut app, dir) = fixture_app("bos");
        app.search = "yok".into();
        app.reselect();
        assert!(app.visible().is_empty());
        assert!(app.current().is_none(), "gizli belge kaydedilememeli");
        app.search.clear();
        app.reselect();
        assert!(app.current().is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn totals_leave_room_for_the_list() {
        // En küçük pencerede listeye en az iki satır kalır.
        assert!(totals_height(215.0) <= 215.0 - 2.0 * ROW_H);
        assert_eq!(totals_height(600.0), 150.0);
        assert!(totals_height(0.0) > 0.0);
    }

    #[test]
    fn replacing_with_nothing_readable_keeps_the_list() {
        let (mut app, dir) = fixture_app("bosdegistir");
        let empty = dir.join("bos-klasor");
        std::fs::create_dir_all(&empty).unwrap();
        for input in [empty, dir.join("bozuk.xml")] {
            app.open(vec![input]);
            app.resolve(Choice::Replace);
            finish(&mut app);
            assert_eq!(app.docs.len(), 6);
            assert_eq!(app.own.as_deref(), Some("1"));
            assert!(!app.msg.as_ref().unwrap().0);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn shown_list_is_computed_once_until_something_changes() {
        let (mut app, dir) = fixture_app("onbellek");
        let first = app.visible();
        assert!(Rc::ptr_eq(&first, &app.visible()));
        app.sort = SortBy::Number;
        assert!(!Rc::ptr_eq(&first, &app.visible()));
        app.clear();
        assert!(app.visible().is_empty() && app.parties.is_empty() && app.months.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_long_taxpayer_name_leaves_room_for_the_direction_choice() {
        const PANEL_W: f32 = 314.0;
        let (mut app, dir) = fixture_app("uzun");
        app.parties[0].1 = "ÇOK UZUN UNVANLI ÖRNEK YAZILIM TİCARET ANONİM ŞİRKETİ".into();
        let ctx = egui::Context::default();
        setup(&ctx);
        let mut used = 0.0;
        // İlk karede yazı tipleri yüklenir.
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                ui.allocate_ui(Vec2::new(PANEL_W, 100.0), |ui| {
                    app.taxpayer(ui);
                    used = ui.min_rect().width();
                });
            });
            // Ekrana çizilmeyecek; doku değişiklikleri atılır.
            output.textures_delta.clear();
        }
        assert!(used <= PANEL_W, "{used}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn new_documents_reset_the_filters() {
        let (mut app, dir) = fixture_app("yeni");
        (app.month, app.direction, app.search) = (Some("2026-10".into()), Some(Direction::Sale), "demir".into());
        app.add(vec![samples().join("ornek-fatura.xml")]);
        finish(&mut app);
        assert_eq!(
            (app.month.as_deref(), app.direction, app.search.as_str()),
            (None, None, "")
        );
        // Eklenen belge seçili mükellefin değilse seçim kalkar; yoksa görünmezdi.
        assert_eq!(app.own, None);
        assert_eq!(app.docs[app.sel].path.file_stem().unwrap(), "ornek-fatura");

        app.own = Some("1".into());
        let copy = dir.join("f.kopya");
        std::fs::copy(dir.join("a.xml"), &copy).unwrap();
        app.add(vec![copy]);
        finish(&mut app);
        assert_eq!(app.own.as_deref(), Some("1"), "seçili mükellef korunur");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
