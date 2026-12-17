// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Masaüstü yardımcıları: PDF açma, üzerine yazmayan dosya adı, geçici yazdırma klasörü.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PRINT_PREFIX: &str = "belgegoz-yazdir-";

/// Dosyayı sistemin varsayılan uygulamasıyla açar. Komut kabuğu kullanılmaz; dosya adındaki
/// `&` gibi karakterler komut olarak yorumlanmaz.
#[cfg(windows)]
pub fn open_file(path: &Path) -> io::Result<()> {
    open_target(std::path::absolute(path)?.as_os_str())
}

#[cfg(windows)]
fn open_target(target: &std::ffi::OsStr) -> io::Result<()> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            verb: *const u16,
            file: *const u16,
            params: *const u16,
            dir: *const u16,
            show: i32,
        ) -> isize;
    }
    const SW_SHOWNORMAL: i32 = 1;

    let file: Vec<u16> = target.encode_wide().chain(Some(0)).collect();
    // SAFETY: `file` NUL ile biter ve çağrı boyunca yaşar; diğer işaretçiler boş bırakılabilir.
    let code = unsafe { ShellExecuteW(null_mut(), null(), file.as_ptr(), null(), null(), SW_SHOWNORMAL) };
    if code > 32 {
        Ok(())
    } else {
        Err(io::Error::other(format!("ShellExecuteW hata kodu {code}")))
    }
}

/// Dosyayı sistemin varsayılan uygulamasıyla açar.
#[cfg(not(windows))]
pub fn open_file(path: &Path) -> io::Result<()> {
    open_target(std::path::absolute(path)?.as_os_str())
}

/// İnternet adresini varsayılan tarayıcıda açar. Yalnızca programın kendi sabit adresi için
/// kullanılır; belgelerden gelen adresler buraya verilmez.
pub fn open_url(url: &str) -> io::Result<()> {
    open_target(url.as_ref())
}

#[cfg(not(windows))]
fn open_target(target: &std::ffi::OsStr) -> io::Result<()> {
    let program = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(program).arg(target).spawn().map(drop)
}

/// Yeni bir dosya oluşturur; `path` doluysa "ad (2).uzantı", "ad (3).uzantı"... dener.
/// Denetim ve oluşturma tek adımdır (`create_new`), araya başka bir dosya veya bağ giremez.
pub fn create_new_file(path: &Path) -> io::Result<(File, PathBuf)> {
    let mut candidate = path.to_path_buf();
    let mut n = 2;
    loop {
        match File::options().write(true).create_new(true).open(&candidate) {
            Ok(file) => return Ok((file, candidate)),
            // Windows'ta aynı adlı bir klasör "erişim engellendi" hatası verebilir.
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists && candidate.symlink_metadata().is_err() => {
                return Err(e);
            }
            Err(_) => {}
        }
        let mut name = path.file_stem().unwrap_or_default().to_os_string();
        name.push(format!(" ({n})"));
        if let Some(ext) = path.extension() {
            name.push(".");
            name.push(ext);
        }
        candidate = path.with_file_name(name);
        n += 1;
    }
}

/// Yazdırma için üretilen PDF'lerin klasörü: yalnız kullanıcıya açıktır, düşürülünce silinir.
#[derive(Default)]
pub struct PrintDir(Option<PathBuf>);

impl PrintDir {
    /// Klasör içinde `stem.pdf` yolunu döndürür; klasör yoksa oluşturur.
    pub fn file(&mut self, stem: &str) -> io::Result<PathBuf> {
        let dir = match &self.0 {
            Some(d) if d.is_dir() => d.clone(),
            _ => self.0.insert(create_private_dir()?).clone(),
        };
        Ok(dir.join(format!("{stem}.pdf")))
    }
}

impl Drop for PrintDir {
    fn drop(&mut self) {
        if let Some(d) = &self.0 {
            // Windows'ta görüntüleyici dosyayı kilitlemiş olabilir; kalanlar sonraki açılışta süpürülür.
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

/// Var olan bir klasörü asla kullanmaz; böylece başkasının hazırladığı yola yazılmaz.
fn create_private_dir() -> io::Result<PathBuf> {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    loop {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("{PRINT_PREFIX}{}-{nanos:x}", std::process::id()));
        match builder.create(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

/// Önceki çalışmalardan kalan, `max_age` süresinden eski yazdırma klasörlerini siler.
pub fn remove_stale_print_dirs(root: &Path, max_age: Duration) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age >= max_age));
        if old && e.file_name().to_string_lossy().starts_with(PRINT_PREFIX) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_dir_is_private_and_removed_on_drop() {
        let mut print = PrintDir::default();
        let file = print.file("fatura").unwrap();
        let dir = file.parent().unwrap().to_path_buf();
        std::fs::write(&file, "x").unwrap();

        assert!(dir.file_name().unwrap().to_string_lossy().starts_with(PRINT_PREFIX));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        }
        assert_eq!(print.file("ikinci").unwrap().parent(), Some(dir.as_path()));
        assert_ne!(
            PrintDir::default().file("fatura").unwrap().parent(),
            Some(dir.as_path())
        );

        drop(print);
        assert!(!dir.exists());
    }

    #[test]
    fn only_old_print_dirs_are_swept() {
        let root = std::env::temp_dir().join(format!("belgegoz-test-{}-sweep", std::process::id()));
        let (ours, other) = (root.join(format!("{PRINT_PREFIX}1")), root.join("baska"));
        std::fs::create_dir_all(&ours).unwrap();
        std::fs::create_dir_all(&other).unwrap();

        remove_stale_print_dirs(&root, Duration::from_secs(3600));
        assert!(ours.exists() && other.exists());

        remove_stale_print_dirs(&root, Duration::ZERO);
        assert!(!ours.exists() && other.exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
