// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! XML -> PDF dönüşümü (CLI ve arayüz ortak kullanır).
use crate::{parser, pdf};
use std::path::Path;

/// UTF-8 değilse (ör. windows-1254) Türkçe karakterleri koruyarak çözer.
fn decode(bytes: Vec<u8>) -> String {
    match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => e
            .into_bytes()
            .into_iter()
            .map(|b| match b {
                0xD0 => 'Ğ',
                0xDD => 'İ',
                0xDE => 'Ş',
                0xF0 => 'ğ',
                0xFD => 'ı',
                0xFE => 'ş',
                o => o as char,
            })
            .collect(),
    }
}

/// XML dosyasını okuyup fatura modeline çevirir.
pub fn load(input: &Path) -> Result<crate::model::Invoice, String> {
    let bytes = std::fs::read(input).map_err(|e| format!("okunamadı: {e}"))?;
    parser::parse(&decode(bytes))
}

pub fn convert(input: &Path, output: &Path) -> Result<(), String> {
    let invoice = load(input)?;
    write_pdf(&invoice, output)
}

pub fn write_pdf(invoice: &crate::model::Invoice, output: &Path) -> Result<(), String> {
    let pdf = pdf::render(invoice)?;
    if let Some(dir) = output.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("klasör oluşturulamadı: {e}"))?;
    }
    std::fs::write(output, pdf).map_err(|e| format!("yazılamadı: {e}"))
}
