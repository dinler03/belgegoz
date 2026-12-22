// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! XML -> PDF dönüşümü (CLI ve arayüz ortak kullanır).
use crate::model::Invoice;
use crate::{desktop, parser, pdf};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// windows-1254'ün 0x80–0x9F aralığı; tanımsız baytlar boşluktur.
const HIGH: [char; 32] = [
    '€', ' ', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', ' ', ' ', ' ', ' ', '‘', '’', '“', '”', '•', '–',
    '—', '˜', '™', 'š', '›', 'œ', ' ', ' ', 'Ÿ',
];

/// UTF-8 değilse (ör. windows-1254) Türkçe karakterleri koruyarak çözer.
fn decode(bytes: Vec<u8>) -> String {
    match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => e
            .into_bytes()
            .into_iter()
            .map(|b| match b {
                0x80..=0x9F => HIGH[usize::from(b - 0x80)],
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

/// Okunacak en büyük XML; olağan belgelerin çok üzerindedir.
pub const MAX_XML_BYTES: u64 = 50 * 1024 * 1024;

/// Yalnız normal dosyaları ve en fazla `MAX_XML_BYTES` kadarını okur.
fn read_document(input: &Path) -> Result<Vec<u8>, String> {
    let fail = |e: std::io::Error| format!("okunamadı: {e}");
    // Boru ve aygıt dosyaları açılmadan elenir: açmak bile programı süresiz bekletebilir.
    if !std::fs::metadata(input).map_err(fail)?.is_file() {
        return Err("okunamadı: normal bir dosya değil".into());
    }
    let mut bytes = Vec::new();
    File::open(input)
        .and_then(|f| f.take(MAX_XML_BYTES + 1).read_to_end(&mut bytes))
        .map_err(fail)?;
    if bytes.len() as u64 > MAX_XML_BYTES {
        return Err(format!("dosya çok büyük (en fazla {} MB)", MAX_XML_BYTES >> 20));
    }
    Ok(bytes)
}

/// XML dosyasını okuyup fatura modeline çevirir.
pub fn load(input: &Path) -> Result<Invoice, String> {
    parser::parse(&decode(read_document(input)?))
}

fn create_parent(output: &Path) -> Result<(), String> {
    match output.parent().filter(|d| !d.as_os_str().is_empty()) {
        Some(dir) => std::fs::create_dir_all(dir).map_err(|e| format!("klasör oluşturulamadı: {e}")),
        None => Ok(()),
    }
}

/// PDF'i `output` yoluna yazar; dosya varsa üzerine yazar (kullanıcının seçtiği yol için).
pub fn write_pdf(invoice: &Invoice, output: &Path) -> Result<(), String> {
    save_pdf(&pdf::render(invoice)?, output)
}

/// Hazır PDF'i `output` yoluna yazar; dosya varsa üzerine yazar.
pub fn save_pdf(pdf: &[u8], output: &Path) -> Result<(), String> {
    create_parent(output)?;
    std::fs::write(output, pdf).map_err(|e| format!("yazılamadı: {e}"))
}

/// Var olan hiçbir dosyanın ya da bağın üzerine yazmadan kaydeder; ad doluysa "ad (2).pdf"...
/// seçilir. Yazılan yolu döndürür.
pub fn write_new_pdf(invoice: &Invoice, output: &Path) -> Result<PathBuf, String> {
    let pdf = pdf::render(invoice)?;
    create_parent(output)?;
    let (mut file, path) = desktop::create_new_file(output).map_err(|e| format!("yazılamadı: {e}"))?;
    if let Err(e) = file.write_all(&pdf) {
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(format!("yazılamadı: {e}"));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workdir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("belgegoz-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn oversized_file_is_rejected() {
        let dir = workdir("buyuk");
        let path = dir.join("buyuk.xml");
        std::fs::File::create(&path)
            .unwrap()
            .set_len(MAX_XML_BYTES + 1)
            .unwrap();

        assert!(load(&path).unwrap_err().contains("çok büyük"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn device_file_is_rejected() {
        assert!(
            load(Path::new("/dev/null"))
                .unwrap_err()
                .contains("normal bir dosya değil")
        );
    }

    #[test]
    fn concurrent_writes_never_share_a_file() {
        let dir = workdir("yaris");
        let invoice = parser::parse(include_str!("../samples/ornek-fatura.xml")).unwrap();
        let target = dir.join("a.pdf");

        let paths: std::collections::HashSet<_> = std::thread::scope(|s| {
            let jobs: Vec<_> = (0..8)
                .map(|_| s.spawn(|| write_new_pdf(&invoice, &target).unwrap()))
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });

        assert_eq!(paths.len(), 8);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn windows_1254_punctuation_survives() {
        assert_eq!(decode(b"\x80 \x93a\x94 \x96 \xDE".to_vec()), "€ “a” – Ş");
    }
}
