// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Belgeyi GİB görünüm düzeninde A4 sayfalara yerleştirir. Önce sayfa başına çizim komutları üretilir
//! (yerleşim), sonra krilla ile PDF'e yazılır. Liberation Sans gömülüdür; Türkçe
//! karakterlerin (ğ, ş, ı, İ, ç, ö, ü) tamamı desteklenir.

use crate::fmt::*;
use crate::gib;
use crate::model::*;
use krilla::{
    Document,
    color::rgb,
    geom::{PathBuilder, Point, Rect, Size, Transform},
    image::Image,
    num::NormalizedF32,
    page::PageSettings,
    paint::{Fill, Stroke},
    text::{Font, TextDirection},
};

type Rgb = [u8; 3];

const INK: Rgb = [0x11, 0x11, 0x11];
const LINE: Rgb = [0x33, 0x33, 0x33];
const WHITE: Rgb = [0xff, 0xff, 0xff];

pub const PW: f32 = 595.28;
pub const PH: f32 = 841.89;
const M: f32 = 28.0;
const CW: f32 = PW - 2.0 * M;
const BOTTOM: f32 = PH - M - 8.0;

pub static REGULAR: &[u8] = include_bytes!("../assets/LiberationSans-Regular.ttf");
pub static BOLD: &[u8] = include_bytes!("../assets/LiberationSans-Bold.ttf");

// ---------------------------------------------------------------- yazı tipleri

struct Fnt {
    face: ttf_parser::Face<'static>,
    font: Font,
    upem: f32,
}

impl Fnt {
    fn new(data: &'static [u8]) -> Result<Self, String> {
        let face = ttf_parser::Face::parse(data, 0).map_err(|e| format!("yazı tipi okunamadı: {e}"))?;
        let upem = face.units_per_em() as f32;
        let font = Font::new(data.to_vec().into(), 0).ok_or("yazı tipi PDF'e eklenemedi")?;
        Ok(Self { face, font, upem })
    }

    /// Yazı tipinde olmayan karakterleri '?' ile, kontrol karakterlerini boşlukla değiştirir.
    fn clean(&self, s: &str) -> String {
        s.chars()
            .map(|c| {
                if c == '\u{a0}' || c.is_control() {
                    ' '
                } else if self.face.glyph_index(c).is_some() {
                    c
                } else {
                    '?'
                }
            })
            .collect()
    }

    /// Karakterin yazı tipi birimindeki genişliği.
    fn advance(&self, c: char) -> f32 {
        self.face
            .glyph_index(c)
            .and_then(|g| self.face.glyph_hor_advance(g))
            .unwrap_or(0) as f32
    }

    fn width(&self, s: &str, size: f32) -> f32 {
        let sum: f32 = s.chars().map(|c| self.advance(c)).sum();
        sum / self.upem * size
    }
}

struct Fonts {
    reg: Fnt,
    bold: Fnt,
}

impl Fonts {
    fn get(&self, bold: bool) -> &Fnt {
        if bold { &self.bold } else { &self.reg }
    }
}

// ------------------------------------------------------------- çizim komutları

pub enum Op {
    Image {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        data: &'static [u8],
    },
    Text {
        x: f32,
        y: f32,
        size: f32,
        bold: bool,
        color: Rgb,
        s: String,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        fill: Option<Rgb>,
        stroke: Option<(Rgb, f32)>,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: Rgb,
        width: f32,
    },
}

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Right,
    Center,
}

struct Layout<'a> {
    f: &'a Fonts,
    pages: Vec<Vec<Op>>,
    page: usize,
    y: f32,
}

impl<'a> Layout<'a> {
    fn new(f: &'a Fonts) -> Self {
        Self {
            f,
            pages: vec![Vec::new()],
            page: 0,
            y: M,
        }
    }

    fn ops(&mut self) -> &mut Vec<Op> {
        &mut self.pages[self.page]
    }

    /// Sonraki sayfaya geçer; yan sütun o sayfayı açmışsa yenisi eklenmez.
    fn new_page(&mut self) {
        self.page += 1;
        if self.page == self.pages.len() {
            self.pages.push(Vec::new());
        }
        self.y = M;
    }

    /// Yan yana sütunlar aynı yerden başlayıp ayrı ayrı akabilsin diye (sayfa, y) konumu.
    fn pos(&self) -> (usize, f32) {
        (self.page, self.y)
    }

    fn seek(&mut self, (page, y): (usize, f32)) {
        (self.page, self.y) = (page, y);
    }

    /// `top`: satırın üst kenarı. Taban çizgisi yazı boyuna göre hesaplanır.
    fn text(&mut self, x: f32, top: f32, size: f32, bold: bool, color: Rgb, s: &str) {
        let s = self.f.get(bold).clean(s);
        if s.trim().is_empty() {
            return;
        }
        self.ops().push(Op::Text {
            x,
            y: top + size * 0.88,
            size,
            bold,
            color,
            s,
        });
    }

    #[allow(clippy::too_many_arguments)] // tek satır metnin tüm çizim özellikleri
    fn text_aligned(&mut self, x: f32, w: f32, top: f32, size: f32, bold: bool, color: Rgb, s: &str, a: Align) {
        let cleaned = self.f.get(bold).clean(s);
        let tw = self.f.get(bold).width(&cleaned, size);
        let px = match a {
            Align::Left => x,
            Align::Right => x + w - tw,
            Align::Center => x + (w - tw) / 2.0,
        };
        self.text(px, top, size, bold, color, &cleaned);
    }

    fn hline(&mut self, x1: f32, x2: f32, y: f32, color: Rgb, width: f32) {
        self.ops().push(Op::Line {
            x1,
            y1: y,
            x2,
            y2: y,
            color,
            width,
        });
    }

    fn vline(&mut self, x: f32, y1: f32, y2: f32, color: Rgb, width: f32) {
        self.ops().push(Op::Line {
            x1: x,
            y1,
            x2: x,
            y2,
            color,
            width,
        });
    }

    /// Sözcük sınırlarında satır kırar; sığmayan uzun sözcükleri karakter bazında böler.
    fn wrap(&self, s: &str, bold: bool, size: f32, w: f32) -> Vec<String> {
        let f = self.f.get(bold);
        let mut out = Vec::new();
        for para in s.split('\n') {
            let para = f.clean(para);
            let mut cur = String::new();
            for word in para.split_whitespace() {
                let mut word = word.to_string();
                // Tek başına sığmayan sözcük: tek geçişte parçala.
                if f.width(&word, size) > w {
                    if !cur.is_empty() {
                        out.push(std::mem::take(&mut cur));
                    }
                    let mut piece = String::new();
                    let mut units = 0.0;
                    for ch in word.chars() {
                        let advance = f.advance(ch);
                        if !piece.is_empty() && (units + advance) / f.upem * size > w {
                            out.push(std::mem::take(&mut piece));
                            units = 0.0;
                        }
                        piece.push(ch);
                        units += advance;
                    }
                    word = piece;
                }
                let cand = if cur.is_empty() {
                    word.clone()
                } else {
                    format!("{cur} {word}")
                };
                if f.width(&cand, size) <= w {
                    cur = cand;
                } else {
                    out.push(std::mem::take(&mut cur));
                    cur = word;
                }
            }
            out.push(cur);
        }
        while out.len() > 1 && out.last().is_some_and(|l| l.is_empty()) {
            out.pop();
        }
        out
    }

    fn ensure(&mut self, h: f32) -> bool {
        if self.y + h > BOTTOM {
            self.new_page();
            true
        } else {
            false
        }
    }
}

// ------------------------------------------------------------------ yerleşim

fn later(a: (usize, f32), b: (usize, f32)) -> (usize, f32) {
    if a > b { a } else { b }
}

/// Satıcı/alıcı bloğu: ad kalın, altında adres ve kimlik satırları.
fn party_block(l: &mut Layout, x: f32, w: f32, p: &Party) {
    for line in l.wrap(p.display_name(), true, 9.0, w) {
        l.ensure(11.5);
        l.text(x, l.y, 9.0, true, INK, &line);
        l.y += 11.5;
    }
    let mut d: Vec<String> = p.address.clone();
    if !p.web.is_empty() {
        d.push(format!("Web Sitesi: {}", p.web));
    }
    if !p.email.is_empty() {
        d.push(format!("E-Posta: {}", p.email));
    }
    if !p.phone.is_empty() {
        d.push(format!("Tel: {}", p.phone));
    }
    if !p.tax_office.is_empty() {
        d.push(format!("Vergi Dairesi: {}", p.tax_office));
    }
    for (scheme, id) in &p.ids {
        d.push(format!("{}: {id}", if scheme.is_empty() { "No" } else { scheme }));
    }
    for text in d {
        for line in l.wrap(&text, false, 8.0, w) {
            l.ensure(10.0);
            l.text(x, l.y, 8.0, false, INK, &line);
            l.y += 10.0;
        }
    }
    l.y += 2.0;
}

fn qr(l: &mut Layout, x: f32, y: f32, size: f32, text: &str) {
    let Ok(code) = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium) else {
        return;
    };
    let n = code.size();
    let m = size / n as f32;
    l.ops().push(Op::Rect {
        x,
        y,
        w: size,
        h: size,
        fill: Some(WHITE),
        stroke: None,
    });
    for row in 0..n {
        let mut col = 0;
        while col < n {
            if !code.get_module(col, row) {
                col += 1;
                continue;
            }
            let start = col;
            while col < n && code.get_module(col, row) {
                col += 1;
            }
            l.ops().push(Op::Rect {
                x: x + start as f32 * m,
                y: y + row as f32 * m,
                w: (col - start) as f32 * m,
                h: m + 0.05,
                fill: Some(INK),
                stroke: None,
            });
        }
    }
}

/// Üst bölüm: solda gönderen, ortada GİB logosu ve belge adı, sağda karekod.
fn header(l: &mut Layout, inv: &Invoice) {
    let start = l.pos();
    let top = l.y;
    let left_w = 215.0;
    l.hline(M, M + left_w, top, LINE, 1.4);
    l.y = top + 6.0;
    party_block(l, M, left_w, &inv.supplier);
    l.hline(M, M + left_w, l.y, LINE, 1.4);
    let left_end = l.pos();
    l.seek(start);

    let (cx, cw) = (M + left_w + 8.0, 170.0);
    let mut cy = top + 6.0;
    if let Some(data) = gib::logo(inv) {
        l.ops().push(Op::Image {
            x: cx + (cw - 66.0) / 2.0,
            y: cy,
            w: 66.0,
            h: 66.0,
            data,
        });
        cy += 74.0;
    } else {
        cy += 34.0;
    }
    let title = match (inv.kind, inv.is_earsiv()) {
        (DocKind::Invoice, true) => "e-Arşiv Fatura",
        _ => inv.title_upper(),
    };
    for line in l.wrap(title, true, 13.0, cw) {
        l.text_aligned(cx, cw, cy, 13.0, true, INK, &line, Align::Center);
        cy += 16.0;
    }

    let size = 108.0;
    qr(l, M + CW - size, top, size, &gib::qr_json(inv));
    l.seek(later(left_end, (start.0, cy.max(top + size))));
    l.y += 12.0;
}

/// Alıcı bloğu (solda) ve belge bilgileri tablosu (sağda), altında ETTN.
fn customer(l: &mut Layout, inv: &Invoice) {
    l.ensure(40.0);
    let start = l.pos();
    let top = l.y;
    let left_w = 250.0;
    l.hline(M, M + left_w, top, LINE, 1.4);
    l.text(M, top + 5.0, 9.0, true, INK, inv.customer_label());
    l.y = top + 17.0;
    party_block(l, M, left_w, &inv.customer);
    l.hline(M, M + left_w, l.y, LINE, 1.4);
    let left_end = l.pos();
    l.seek(start);

    let w = inv.doc_word();
    let mut rows: Vec<(String, String)> = vec![
        ("Özelleştirme No".into(), inv.customization_id.clone()),
        ("Senaryo".into(), inv.profile_id.clone()),
        (format!("{w} Tipi"), inv.type_code.clone()),
        (format!("{w} No"), inv.id.clone()),
        (format!("{w} Tarihi"), fmt_date(&inv.issue_date)),
        (format!("{w} Saati"), fmt_time(&inv.issue_time)),
    ];
    for (id, d) in &inv.despatch_refs {
        rows.push(("İrsaliye No".into(), id.clone()));
        rows.push(("İrsaliye Tarihi".into(), fmt_date(d)));
    }
    if let Some((id, d)) = &inv.order_ref {
        rows.push(("Sipariş No".into(), id.clone()));
        rows.push(("Sipariş Tarihi".into(), fmt_date(d)));
    }
    rows.push(("Vade Tarihi".into(), fmt_date(&inv.due_date)));
    if inv.has_prices() && currency_label(&inv.currency) != "TL" {
        rows.push(("Para Birimi".into(), inv.currency.clone()));
        rows.push(("Döviz Kuru".into(), fmt_num(&inv.exchange_rate, 2, 6)));
    }
    rows.extend(inv.extra_info.iter().cloned());

    let (tx, tw, lw) = (M + CW - 232.0, 232.0, 92.0);
    for (label, value) in rows.iter().filter(|(_, v)| !v.trim().is_empty()) {
        let lines = l.wrap(value, false, 8.0, tw - lw - 8.0);
        let mut rest = &lines[..];
        let mut label = format!("{label}:");
        while !rest.is_empty() {
            // Sayfaya sığabilen satır bölünmez; daha uzunu parçalara ayrılır.
            l.ensure((rest.len() as f32 * 10.0 + 4.0).min(BOTTOM - M));
            let fit = if l.y + rest.len() as f32 * 10.0 + 4.0 <= BOTTOM {
                rest.len()
            } else {
                (((BOTTOM - l.y - 4.0) / 10.0) as usize).clamp(1, rest.len())
            };
            let (now, after) = rest.split_at(fit);
            let (y, h) = (l.y, now.len() as f32 * 10.0 + 4.0);
            l.ops().push(Op::Rect {
                x: tx,
                y,
                w: tw,
                h,
                fill: None,
                stroke: Some((LINE, 0.5)),
            });
            l.vline(tx + lw, y, y + h, LINE, 0.5);
            l.text(tx + 4.0, y + 2.5, 8.0, true, INK, &std::mem::take(&mut label));
            for (i, line) in now.iter().enumerate() {
                l.text(tx + lw + 4.0, y + 2.5 + i as f32 * 10.0, 8.0, false, INK, line);
            }
            l.y += h;
            rest = after;
            if !rest.is_empty() {
                l.new_page();
            }
        }
    }

    l.seek(later(left_end, l.pos()));
    l.y += 8.0;
    if !inv.uuid.is_empty() {
        l.ensure(15.0);
        l.text(M, l.y, 8.5, true, INK, "ETTN:");
        l.text(M + 32.0, l.y, 8.5, false, INK, &inv.uuid);
        l.y += 15.0;
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ColId {
    Seq,
    Desc,
    Qty,
    Price,
    DiscRate,
    Disc,
    VatPct,
    VatAmt,
    OtherTax,
    Amount,
}

struct Col {
    id: ColId,
    title: &'static str,
    w: f32,
    align: Align,
}

/// GİB sütun sırası. Faturada tüm sütunlar yer alır; irsaliyede fiyat, makbuzda boş vergi sütunları yoktur.
fn columns(inv: &Invoice) -> Vec<Col> {
    let prices = inv.has_prices();
    let invoice = inv.kind == DocKind::Invoice;
    let has_disc = prices && (invoice || inv.lines.iter().any(|x| !x.allowances.is_empty()));
    let has_vat = prices && (invoice || inv.lines.iter().any(|x| !x.vat_amount.is_empty()));
    let has_other = prices && (invoice || inv.lines.iter().any(|x| !x.other_taxes.is_empty()));
    let col = |id, title, w, align| Col { id, title, w, align };
    let mut c = vec![
        col(ColId::Seq, "Sıra No", 22.0, Align::Center),
        col(ColId::Desc, "Mal Hizmet", 0.0, Align::Left),
        col(ColId::Qty, "Miktar", 46.0, Align::Right),
    ];
    if prices {
        c.push(col(ColId::Price, "Birim Fiyat", 56.0, Align::Right));
    }
    if has_disc {
        c.push(col(ColId::DiscRate, "İskonto/ Arttırım Oranı", 42.0, Align::Right));
        c.push(col(ColId::Disc, "İskonto/ Arttırım Tutarı", 48.0, Align::Right));
    }
    if has_vat {
        c.push(col(ColId::VatPct, "KDV Oranı", 30.0, Align::Right));
        c.push(col(ColId::VatAmt, "KDV Tutarı", 50.0, Align::Right));
    }
    if has_other {
        c.push(col(ColId::OtherTax, "Diğer Vergiler", 50.0, Align::Right));
    }
    if prices {
        c.push(col(ColId::Amount, "Mal Hizmet Tutarı", 62.0, Align::Right));
    }
    // Makbuzda kesintiler bu sütundadır; "Mal Hizmet"e yer kaldıkça genişletilir.
    if !invoice && let Some(i) = c.iter().position(|x| x.id == ColId::OtherTax) {
        let rest: f32 = c.iter().map(|x| x.w).sum::<f32>() - c[i].w;
        c[i].w = (CW - rest - 140.0).clamp(50.0, 130.0);
    }
    let fixed: f32 = c.iter().map(|x| x.w).sum();
    c[1].w = CW - fixed;
    c
}

const PAD: f32 = 2.5;
/// Sütun başlıkları en çok üç satıra kırılır.
const TABLE_HEADER_MAX: f32 = 32.0;

fn table_header(l: &mut Layout, cols: &[Col]) {
    let size = 7.0;
    let wrapped: Vec<Vec<String>> = cols
        .iter()
        .map(|c| l.wrap(c.title, true, size, c.w - 2.0 * PAD))
        .collect();
    let n = wrapped.iter().map(|v| v.len()).max().unwrap_or(1);
    let h = n as f32 * size * 1.25 + 2.0 * PAD;
    let y = l.y;
    l.ops().push(Op::Rect {
        x: M,
        y,
        w: CW,
        h,
        fill: None,
        stroke: Some((LINE, 0.6)),
    });
    let mut x = M;
    for (i, c) in cols.iter().enumerate() {
        if i > 0 {
            l.vline(x, y, y + h, LINE, 0.4);
        }
        let mut ty = y + PAD + ((n - wrapped[i].len()) as f32) * size * 1.25 / 2.0;
        for line in &wrapped[i] {
            l.text_aligned(
                x + PAD,
                c.w - 2.0 * PAD,
                ty,
                size,
                true,
                INK,
                line,
                if c.align == Align::Left {
                    Align::Left
                } else {
                    Align::Center
                },
            );
            ty += size * 1.25;
        }
        x += c.w;
    }
    l.y = y + h;
}

type Seg = (String, f32, bool, Rgb);

fn one(s: String, bold: bool) -> Vec<Seg> {
    vec![(s, 7.5, bold, INK)]
}

fn lines_table(l: &mut Layout, inv: &Invoice) {
    let cur = &inv.currency;
    let cols = columns(inv);
    l.ensure(TABLE_HEADER_MAX + 15.0);
    table_header(l, &cols);

    for line in &inv.lines {
        let mut cells: Vec<Vec<Seg>> = Vec::with_capacity(cols.len());
        for c in &cols {
            cells.push(match c.id {
                ColId::Seq => one(line.id.clone(), false),
                ColId::Desc => {
                    let dw = c.w - 2.0 * PAD;
                    let mut desc: Vec<Seg> = l
                        .wrap(&line.name, false, 7.5, dw)
                        .into_iter()
                        .map(|s| (s, 7.5, false, INK))
                        .collect();
                    let codes = [
                        line.description.clone(),
                        if line.seller_code.is_empty() {
                            String::new()
                        } else {
                            format!("Satıcı Kodu: {}", line.seller_code)
                        },
                        if line.buyer_code.is_empty() {
                            String::new()
                        } else {
                            format!("Alıcı Kodu: {}", line.buyer_code)
                        },
                        line.note.clone(),
                    ];
                    for text in codes.iter().filter(|s| !s.is_empty()) {
                        for s in l.wrap(text, false, 6.5, dw) {
                            desc.push((s, 6.5, false, INK));
                        }
                    }
                    desc
                }
                ColId::Qty => one(
                    format!("{} {}", fmt_num(&line.qty, 0, 4), unit_label(&line.unit_code))
                        .trim()
                        .to_string(),
                    false,
                ),
                ColId::Price => one(money(&line.unit_price, cur), false),
                // Birden çok iskonto/artırım alt alta yazılır; oran ve tutar aynı satıra gelir.
                ColId::DiscRate => line
                    .allowances
                    .iter()
                    .flat_map(|a| {
                        let rate = if a.rate_percent.is_empty() {
                            String::new()
                        } else {
                            format!("%{}", fmt_num(&a.rate_percent, 0, 2))
                        };
                        one(rate, false)
                    })
                    .collect(),
                ColId::Disc => line
                    .allowances
                    .iter()
                    .flat_map(|a| {
                        let sign = if a.is_charge { "+" } else { "" };
                        one(format!("{sign}{}", money(&a.amount, cur)), false)
                    })
                    .collect(),
                ColId::VatPct => one(
                    if line.vat_percent.is_empty() {
                        String::new()
                    } else {
                        format!("%{}", fmt_num(&line.vat_percent, 0, 2))
                    },
                    false,
                ),
                ColId::VatAmt => one(money(&line.vat_amount, cur), false),
                ColId::OtherTax => {
                    let mut v = Vec::new();
                    for (name, amount) in &line.other_taxes {
                        for s in l.wrap(&format!("{name}={}", money(amount, cur)), false, 6.5, c.w - 2.0 * PAD) {
                            v.push((s, 6.5, false, INK));
                        }
                    }
                    v
                }
                ColId::Amount => one(money(&line.line_amount, cur), false),
            });
        }

        // Bir sayfaya sığmayacak kadar yüksek satır parçalara bölünür.
        while row_height(&cells) > BOTTOM - M - TABLE_HEADER_MAX {
            if BOTTOM - l.y < 30.0 {
                l.new_page();
                table_header(l, &cols);
            }
            let avail = BOTTOM - l.y - 2.0 * PAD;
            let part: Vec<Vec<Seg>> = cells
                .iter_mut()
                .map(|segs| {
                    let mut h = 0.0;
                    let fit = segs.iter().take_while(|s| {
                        h += s.1 * 1.3;
                        h <= avail
                    });
                    let n = fit.count().max(usize::from(!segs.is_empty()));
                    segs.drain(..n).collect()
                })
                .collect();
            table_row(l, &cols, &part);
        }
        if l.ensure(row_height(&cells)) {
            table_header(l, &cols);
        }
        table_row(l, &cols, &cells);
    }
}

fn row_height(cells: &[Vec<Seg>]) -> f32 {
    cells
        .iter()
        .map(|segs| segs.iter().map(|s| s.1 * 1.3).sum::<f32>())
        .fold(0.0, f32::max)
        + 2.0 * PAD
}

fn table_row(l: &mut Layout, cols: &[Col], cells: &[Vec<Seg>]) {
    let (y, row_h) = (l.y, row_height(cells));
    let mut x = M;
    for (i, c) in cols.iter().enumerate() {
        l.vline(x, y, y + row_h, LINE, if i == 0 { 0.6 } else { 0.4 });
        let mut ty = y + PAD;
        for (s, size, bold, color) in &cells[i] {
            let avail = c.w - 2.0 * PAD;
            let tw = l.f.get(*bold).width(s, *size);
            let fit = if tw > avail { *size * avail / tw } else { *size };
            l.text_aligned(x + PAD, avail, ty, fit, *bold, *color, s, c.align);
            ty += size * 1.3;
        }
        x += c.w;
    }
    l.vline(M + CW, y, y + row_h, LINE, 0.6);
    l.hline(M, M + CW, y + row_h, LINE, 0.5);
    l.y = y + row_h;
}

/// GİB toplam tablosu: sağa yaslı, her satırı çerçeveli.
fn totals(l: &mut Layout, inv: &Invoice) {
    let t = &inv.totals;
    let cur = &inv.currency;
    let mut rows: Vec<(String, String)> = Vec::new();
    let mut push = |label: String, value: &str| {
        if !value.trim().is_empty() {
            rows.push((label, money(value, cur)));
        }
    };
    let pct = |s: &TaxSub| {
        if s.percent.is_empty() {
            String::new()
        } else {
            format!("(%{})", fmt_num(&s.percent, 0, 2))
        }
    };
    let name = |s: &TaxSub| {
        if s.name.is_empty() {
            "Vergi".to_string()
        } else {
            s.name.clone()
        }
    };

    push("Mal Hizmet Toplam Tutarı".into(), &t.line_ext);
    if inv.kind == DocKind::Invoice || !is_zero(&t.allowance) {
        let v = if t.allowance.is_empty() { "0" } else { &t.allowance };
        if inv.has_prices() && !t.line_ext.is_empty() {
            push("Toplam İskonto".into(), v);
        }
    }
    if !is_zero(&t.charge) {
        push("Toplam Arttırım".into(), &t.charge);
    }
    for s in &inv.tax_subtotals {
        if inv.kind == DocKind::Invoice {
            push(format!("{} Matrahı{}", name(s), pct(s)), &s.taxable);
        }
        push(format!("{}{}{}", inv.tax_prefix(), name(s), pct(s)), &s.amount);
    }
    for s in &inv.withholding {
        push(format!("Hesaplanan KDV Tevkifat{}", pct(s)), &s.amount);
        push("Tevkifata Tabi İşlem Tutarı".into(), &s.taxable);
    }
    push("Vergiler Dahil Toplam Tutar".into(), &t.tax_incl);
    if !is_zero(&t.rounding) {
        push("Yuvarlama".into(), &t.rounding);
    }
    push("Ödenecek Tutar".into(), &t.payable);
    let rate: f64 = inv.exchange_rate.parse().unwrap_or(0.0);
    if currency_label(cur) != "TL"
        && rate > 0.0
        && let Ok(p) = t.payable.parse::<f64>()
    {
        rows.push((
            "Ödenecek Tutar (TL)".into(),
            format!("{} TL", fmt_num(&format!("{:.2}", p * rate), 2, 2)),
        ));
    }
    if rows.is_empty() {
        return;
    }

    let (bw, lw) = (300.0, 190.0);
    let bx = M + CW - bw;
    l.y += 8.0;
    l.ensure((rows.len() as f32 * 14.0).min(BOTTOM - M));
    for (label, value) in &rows {
        let lines = l.wrap(label, true, 8.0, lw - 10.0);
        let mut rest = &lines[..];
        let mut value = value.as_str();
        while !rest.is_empty() {
            // Uzun etiket birkaç satıra, sayfadan uzunu birkaç sayfaya bölünür.
            l.ensure((rest.len() as f32 * 10.0 + 4.0).min(BOTTOM - M));
            let fit = if l.y + rest.len() as f32 * 10.0 + 4.0 <= BOTTOM {
                rest.len()
            } else {
                (((BOTTOM - l.y - 4.0) / 10.0) as usize).clamp(1, rest.len())
            };
            let (now, after) = rest.split_at(fit);
            let (y, h) = (l.y, now.len() as f32 * 10.0 + 4.0);
            l.ops().push(Op::Rect {
                x: bx,
                y,
                w: bw,
                h,
                fill: None,
                stroke: Some((LINE, 0.5)),
            });
            l.vline(bx + lw, y, y + h, LINE, 0.5);
            for (i, line) in now.iter().enumerate() {
                let top = y + 3.0 + i as f32 * 10.0;
                l.text_aligned(bx, lw - 5.0, top, 8.0, true, INK, line, Align::Right);
            }
            // Sığmayan tutar tablo hücreleri gibi küçültülür.
            let (avail, width) = (bw - lw - 10.0, l.f.reg.width(value, 8.0));
            let size = if width > avail { 8.0 * avail / width } else { 8.0 };
            let amount = std::mem::take(&mut value);
            l.text_aligned(bx + lw, bw - lw - 5.0, y + 3.0, size, false, INK, amount, Align::Right);
            l.y += h;
            rest = after;
            if !rest.is_empty() {
                l.new_page();
            }
        }
    }
}

/// Alttaki çerçeveli not alanı.
fn notes(l: &mut Layout, inv: &Invoice) {
    let mut items: Vec<String> = Vec::new();
    for s in inv.tax_subtotals.iter().chain(inv.withholding.iter()) {
        if !s.reason.is_empty() {
            let m = format!("Vergi İstisna Muafiyet Sebebi: {}", s.reason);
            if !items.contains(&m) {
                items.push(m);
            }
        }
    }
    items.extend(inv.notes.iter().map(|n| format!("Not: {n}")));
    items.extend(inv.payment_info.iter().map(|p| format!("Ödeme: {p}")));
    if items.is_empty() {
        return;
    }
    let lines: Vec<String> = items.iter().flat_map(|i| l.wrap(i, false, 8.0, CW - 12.0)).collect();
    l.y += 10.0;
    let mut rest = &lines[..];
    while !rest.is_empty() {
        l.ensure(24.0);
        let fit = (((BOTTOM - l.y - 8.0) / 11.0) as usize).clamp(1, rest.len());
        let (now, later) = rest.split_at(fit);
        let h = now.len() as f32 * 11.0 + 8.0;
        let y0 = l.y;
        l.ops().push(Op::Rect {
            x: M,
            y: y0,
            w: CW,
            h,
            fill: None,
            stroke: Some((LINE, 0.8)),
        });
        for (i, line) in now.iter().enumerate() {
            l.text(M + 6.0, l.y + 5.0 + i as f32 * 11.0, 8.0, false, INK, line);
        }
        l.y += h;
        rest = later;
        if !rest.is_empty() {
            l.new_page();
        }
    }
}

/// Birden çok sayfada sayfa numarası.
fn footers(l: &mut Layout) {
    let n = l.pages.len();
    if n < 2 {
        return;
    }
    for i in 0..n {
        let s = format!("Sayfa {} / {n}", i + 1);
        let w = l.f.reg.width(&s, 7.5);
        l.pages[i].push(Op::Text {
            x: M + CW - w,
            y: PH - M + 10.0,
            size: 7.5,
            bold: false,
            color: INK,
            s,
        });
    }
}

/// Belgeyi sayfa sayfa çizim komutlarına dönüştürür (PDF ve ekran önizlemesi ortak kullanır).
pub fn layout(inv: &Invoice) -> Result<Vec<Vec<Op>>, String> {
    let fonts = Fonts {
        reg: Fnt::new(REGULAR)?,
        bold: Fnt::new(BOLD)?,
    };
    let mut l = Layout::new(&fonts);
    header(&mut l, inv);
    customer(&mut l, inv);
    lines_table(&mut l, inv);
    totals(&mut l, inv);
    notes(&mut l, inv);
    footers(&mut l);
    Ok(l.pages)
}

// ---------------------------------------------------------------- PDF yazımı

fn paint(c: Rgb) -> Fill {
    Fill {
        paint: rgb::Color::new(c[0], c[1], c[2]).into(),
        opacity: NormalizedF32::ONE,
        rule: Default::default(),
    }
}

fn stroke(c: Rgb, w: f32) -> Stroke {
    Stroke {
        paint: rgb::Color::new(c[0], c[1], c[2]).into(),
        width: w,
        ..Default::default()
    }
}

pub fn render(inv: &Invoice) -> Result<Vec<u8>, String> {
    render_all([inv])
}

/// Belgeleri verilen sırayla tek PDF'te toplar; her belge yeni sayfadan başlar.
pub fn render_all<'a>(invoices: impl IntoIterator<Item = &'a Invoice>) -> Result<Vec<u8>, String> {
    let fonts = Fonts {
        reg: Fnt::new(REGULAR)?,
        bold: Fnt::new(BOLD)?,
    };
    let mut doc = Document::new();
    let mut empty = true;
    for inv in invoices {
        add_pages(&mut doc, &fonts, &layout(inv)?)?;
        empty = false;
    }
    if empty {
        return Err("PDF'e yazılacak belge yok".into());
    }
    doc.finish().map_err(|e| format!("PDF oluşturulamadı: {e:?}"))
}

fn add_pages(doc: &mut Document, fonts: &Fonts, pages: &[Vec<Op>]) -> Result<(), String> {
    for ops in pages {
        let mut page = doc.start_page_with(PageSettings::from_wh(PW, PH).ok_or("geçersiz sayfa boyutu")?);
        let mut surf = page.surface();
        for op in ops {
            match op {
                Op::Image { x, y, w, h, data } => {
                    let img = Image::from_jpeg(data.to_vec().into(), true)?;
                    let Some(size) = Size::from_wh(*w, *h) else { continue };
                    surf.push_transform(&Transform::from_translate(*x, *y));
                    surf.draw_image(img, size);
                    surf.pop();
                }
                Op::Text {
                    x,
                    y,
                    size,
                    bold,
                    color,
                    s,
                } => {
                    surf.set_stroke(None);
                    surf.set_fill(Some(paint(*color)));
                    surf.draw_text(
                        Point::from_xy(*x, *y),
                        fonts.get(*bold).font.clone(),
                        *size,
                        s,
                        false,
                        TextDirection::Auto,
                    );
                }
                Op::Rect {
                    x,
                    y,
                    w,
                    h,
                    fill,
                    stroke: st,
                } => {
                    let Some(r) = Rect::from_xywh(*x, *y, *w, *h) else {
                        continue;
                    };
                    let mut pb = PathBuilder::new();
                    pb.push_rect(r);
                    let Some(path) = pb.finish() else { continue };
                    surf.set_fill(fill.map(paint));
                    surf.set_stroke(st.map(|(c, w)| stroke(c, w)));
                    surf.draw_path(&path);
                }
                Op::Line {
                    x1,
                    y1,
                    x2,
                    y2,
                    color,
                    width,
                } => {
                    let mut pb = PathBuilder::new();
                    pb.move_to(*x1, *y1);
                    pb.line_to(*x2, *y2);
                    let Some(path) = pb.finish() else { continue };
                    surf.set_fill(None);
                    surf.set_stroke(Some(stroke(*color, *width)));
                    surf.draw_path(&path);
                }
            }
        }
        surf.finish();
        page.finish();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page_count(pdf: &[u8]) -> usize {
        const PAGE: &[u8] = b"/Type/Page";
        pdf.windows(PAGE.len() + 1)
            .filter(|w| w.starts_with(PAGE) && w[PAGE.len()] != b's')
            .count()
    }

    #[test]
    fn merged_pdf_holds_every_page_of_every_document() {
        let parse = |x| crate::parser::parse(x).unwrap();
        let docs = [
            parse(include_str!("../samples/ornek-fatura.xml")),
            parse(include_str!("../samples/ornek-irsaliye.xml")),
        ];
        let pages: usize = docs.iter().map(|d| layout(d).unwrap().len()).sum();
        assert_eq!(page_count(&render_all(&docs).unwrap()), pages);
        assert!(render_all([]).is_err(), "boş PDF üretilmemeli");
    }

    #[test]
    fn long_word_is_split_quickly() {
        let fonts = Fonts {
            reg: Fnt::new(REGULAR).unwrap(),
            bold: Fnt::new(BOLD).unwrap(),
        };
        let layout = Layout::new(&fonts);
        let word = "A".repeat(60_000);

        let start = std::time::Instant::now();
        let lines = layout.wrap(&word, false, 8.0, 100.0);

        assert!(start.elapsed().as_secs() < 3, "satır kırma {:?} sürdü", start.elapsed());
        assert_eq!(lines.concat(), word);
        assert!(lines.iter().all(|l| fonts.reg.width(l, 8.0) <= 100.0));
    }

    const SAMPLE: &str = include_str!("../samples/ornek-fatura.xml");

    /// Örnek faturayı yerleştirir; sayfa dışında çizim olmadığını doğrulayıp bütün metni döndürür.
    fn text_within_pages(xml: &str) -> String {
        let pages = layout(&crate::parser::parse(xml).unwrap()).unwrap();
        let limit = PH - M + 11.0;
        let mut all = String::new();
        for op in pages.iter().flatten() {
            let bottom = match op {
                Op::Text { y, s, .. } => {
                    all.push_str(s);
                    all.push(' ');
                    *y
                }
                Op::Rect { y, h, .. } | Op::Image { y, h, .. } => y + h,
                Op::Line { y1, y2, .. } => y1.max(*y2),
            };
            assert!(bottom <= limit, "sayfa dışında çizim: y = {bottom}");
        }
        all
    }

    /// `before` metninden önce `count` adet üretilmiş eleman ekler.
    fn insert(before: &str, count: usize, element: impl Fn(usize) -> String) -> String {
        let extra: String = (0..count).map(element).collect();
        SAMPLE.replacen(before, &format!("{extra}{before}"), 1)
    }

    fn assert_all(text: &str, prefix: &str, count: usize) {
        for i in 0..count {
            assert!(text.contains(&format!("{prefix}{i}x")), "{prefix}{i}x kayboldu");
        }
    }

    #[test]
    fn many_despatch_refs_flow_to_next_page() {
        let xml = insert("<cac:DespatchDocumentReference>", 80, |i| {
            format!("<cac:DespatchDocumentReference><cbc:ID>IRS{i}x</cbc:ID></cac:DespatchDocumentReference>")
        });
        assert_all(&text_within_pages(&xml), "IRS", 80);
    }

    #[test]
    fn long_party_block_flows_to_next_page() {
        let xml = insert("<cac:PartyName>", 150, |i| {
            format!("<cac:PartyIdentification><cbc:ID schemeID=\"KOD\">K{i}x</cbc:ID></cac:PartyIdentification>")
        });
        assert_all(&text_within_pages(&xml), "K", 150);
    }

    #[test]
    fn line_taller_than_a_page_is_split() {
        let words: String = (0..3000).map(|i| format!("s{i}x ")).collect();
        let xml = SAMPLE.replacen("USB bağlantılı, 2 yıl garantili", &words, 1);
        assert_all(&text_within_pages(&xml), "s", 3000);
    }

    #[test]
    fn long_totals_and_header_value_stay_on_pages() {
        let xml = insert("<cac:TaxSubtotal>", 80, |i| {
            format!(
                "<cac:TaxSubtotal><cbc:TaxAmount>1</cbc:TaxAmount><cac:TaxCategory><cac:TaxScheme><cbc:Name>V{i}x</cbc:Name></cac:TaxScheme></cac:TaxCategory></cac:TaxSubtotal>"
            )
        });
        assert_all(&text_within_pages(&xml), "V", 80);
        let id: String = (0..900).map(|i| format!("n{i}x ")).collect();
        assert_all(&text_within_pages(&SAMPLE.replace("ABC2026000000001", &id)), "n", 900);
    }

    #[test]
    fn long_tax_name_stays_inside_totals_box() {
        let name = "Uzun vergi adı ".repeat(20);
        let xml = SAMPLE.replace("<cbc:Name>KDV</cbc:Name>", &format!("<cbc:Name>{name}</cbc:Name>"));
        let pages = layout(&crate::parser::parse(&xml).unwrap()).unwrap();
        for op in pages.iter().flatten() {
            if let Op::Text { x, s, .. } = op {
                assert!(*x >= M - 0.1, "sol kenardan taşıyor: x = {x}, {s}");
            }
        }
        text_within_pages(&xml);
    }

    #[test]
    fn receipt_deductions_fit_on_one_line_each() {
        let tax = "<cac:TaxTotal><cbc:TaxAmount>6575.80</cbc:TaxAmount><cac:TaxSubtotal><cbc:TaxAmount>6575.80</cbc:TaxAmount>\
                   <cbc:Percent>1</cbc:Percent><cac:TaxCategory><cac:TaxScheme><cbc:Name>G.V. Stopaj Oranı</cbc:Name>\
                   </cac:TaxScheme></cac:TaxCategory></cac:TaxSubtotal></cac:TaxTotal>";
        let xml = include_str!("../samples/ornek-mustahsil.xml").replacen("<cac:Item>", &format!("{tax}<cac:Item>"), 1);
        let pages = layout(&crate::parser::parse(&xml).unwrap()).unwrap();
        let whole = pages
            .iter()
            .flatten()
            .any(|op| matches!(op, Op::Text { s, .. } if s == "G.V. Stopaj Oranı (%1)=6.575,80 TL"));
        assert!(whole, "kesinti satırı bölünmüş");
    }
}
