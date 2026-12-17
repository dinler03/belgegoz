// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
use belge::convert::{load, write_new_pdf, write_pdf};
use belge::desktop::open_file;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
belgegoz-cli — e-Fatura, e-Arşiv, e-Müstahsil ve e-İrsaliye XML dosyalarını PDF'e çevirir

KULLANIM:
    belgegoz-cli [SEÇENEKLER] <fatura.xml | klasör>...

SEÇENEKLER:
    -o, --output <yol>   Çıktı PDF dosyası (tek girdi) veya klasörü (çok girdi).
                         Verilmezse PDF, XML'in yanına aynı adla kaydedilir.
    -a, --open           Oluşan PDF'i varsayılan görüntüleyici ile aç.
    -h, --help           Bu yardımı göster.
    -V, --version        Sürümü göster.

Bir klasör verilirse içindeki tüm .xml dosyaları dönüştürülür.
Aynı adlı PDF varsa üzerine yazılmaz, adına (2), (3)... eklenir; yalnız -o ile verilen
.pdf dosyasının üzerine yazılır.
";

#[derive(Default)]
struct Args {
    inputs: Vec<PathBuf>,
    output: Option<PathBuf>,
    open: bool,
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut a = Args::default();
    let mut it = std::env::args_os().skip(1);
    while let Some(arg) = it.next() {
        match arg.to_str() {
            Some("-h" | "--help") => {
                print!("{USAGE}");
                return Ok(None);
            }
            Some("-V" | "--version") => {
                println!("belgegoz-cli {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            Some("-a" | "--open") => a.open = true,
            Some("-o" | "--output") => {
                a.output = Some(it.next().ok_or("-o için bir yol gerekli")?.into());
            }
            Some(s) if s.starts_with('-') && s.len() > 1 => return Err(format!("bilinmeyen seçenek: {s}")),
            _ => a.inputs.push(arg.into()),
        }
    }
    Ok(Some(a))
}

/// Dosya adlarını ve klasörlerdeki .xml dosyalarını düz bir listeye açar.
fn expand(inputs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for p in inputs {
        if p.is_dir() {
            let rd = std::fs::read_dir(p).map_err(|e| format!("{}: {e}", p.display()))?;
            let mut found: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|f| f.is_file() && f.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml")))
                .collect();
            found.sort();
            files.extend(found);
        } else {
            files.push(p.clone());
        }
    }
    Ok(files)
}

/// İstenen çıktı yolu ve üzerine yazılıp yazılamayacağı: yalnız `-o` ile adı verilen .pdf yazılabilir.
fn output_for(input: &Path, out: &Option<PathBuf>, multi: bool) -> (PathBuf, bool) {
    let name = input.with_extension("pdf");
    match out {
        None => (name, false),
        Some(o) if !multi && o.extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf")) => (o.clone(), true),
        Some(o) => (o.join(name.file_name().unwrap_or_default()), false),
    }
}

fn convert(input: &Path, (output, overwrite): (PathBuf, bool)) -> Result<PathBuf, String> {
    let invoice = load(input)?;
    if overwrite {
        write_pdf(&invoice, &output).map(|()| output)
    } else {
        write_new_pdf(&invoice, &output)
    }
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(Some(a)) => a,
        Ok(None) => return ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Hata: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    if args.inputs.is_empty() {
        print!("{USAGE}");
        #[cfg(windows)]
        {
            println!(
                "\nBir XML dosyasını bu programın üzerine sürükleyip bırakabilirsiniz. Çıkmak için Enter'a basın."
            );
            let _ = std::io::stdin().read_line(&mut String::new());
        }
        return ExitCode::from(2);
    }

    let files = match expand(&args.inputs) {
        Ok(f) if !f.is_empty() => f,
        Ok(_) => {
            eprintln!("Hata: dönüştürülecek .xml dosyası bulunamadı");
            return ExitCode::FAILURE;
        }
        Err(e) => {
            eprintln!("Hata: {e}");
            return ExitCode::FAILURE;
        }
    };

    let multi = files.len() > 1;
    let mut failed = 0usize;
    for f in &files {
        match convert(f, output_for(f, &args.output, multi)) {
            Ok(out) => {
                println!("{} -> {}", f.display(), out.display());
                if args.open
                    && let Err(e) = open_file(&out)
                {
                    eprintln!("  PDF açılamadı: {e}");
                }
            }
            Err(e) => {
                failed += 1;
                eprintln!("{}: HATA: {e}", f.display());
            }
        }
    }
    if failed > 0 {
        eprintln!("{failed}/{} dosya dönüştürülemedi", files.len());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
