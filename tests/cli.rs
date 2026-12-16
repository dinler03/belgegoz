// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Komut satırı aracının dosya yazma davranışı.

use std::path::{Path, PathBuf};
use std::process::Command;

/// İçinde örnek fatura bulunan boş bir deneme klasörü.
fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("belgegoz-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("fatura.xml"), include_str!("../samples/ornek-fatura.xml")).unwrap();
    dir
}

fn run(dir: &Path, args: &[&str]) {
    let status = Command::new(env!("CARGO_BIN_EXE_belgegoz-cli"))
        .current_dir(dir)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success());
}

fn is_pdf(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|b| b.starts_with(b"%PDF"))
}

#[test]
fn existing_pdf_is_not_overwritten() {
    let dir = workdir("koru");
    std::fs::write(dir.join("fatura.pdf"), "asil").unwrap();

    run(&dir, &["fatura.xml"]);
    run(&dir, &["fatura.xml"]);

    assert_eq!(std::fs::read(dir.join("fatura.pdf")).unwrap(), b"asil");
    assert!(is_pdf(&dir.join("fatura (2).pdf")));
    assert!(is_pdf(&dir.join("fatura (3).pdf")));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn explicit_output_file_is_overwritten() {
    let dir = workdir("acik");
    std::fs::write(dir.join("cikti.pdf"), "eski").unwrap();

    run(&dir, &["fatura.xml", "-o", "cikti.pdf"]);

    assert!(is_pdf(&dir.join("cikti.pdf")));
    std::fs::remove_dir_all(dir).unwrap();
}
