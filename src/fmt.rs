// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Türkçe biçimlendirme yardımcıları (sayı, tarih, birim, etiketler).

/// "1234.5" -> "1.234,50". XML'deki ondalık metin üzerinde çalışır (float hatası yok).
/// `min_dec`: en az ondalık hane, `max_dec`: en fazla ondalık hane (fazlası kırpılır).
pub fn fmt_num(s: &str, min_dec: usize, max_dec: usize) -> String {
    let t = s.trim();
    if t.is_empty() {
        return String::new();
    }
    let (neg, body) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    let digits_ok = |x: &str| x.bytes().all(|b| b.is_ascii_digit());
    if !digits_ok(int) || !digits_ok(frac) || (int.is_empty() && frac.is_empty()) {
        return t.to_string();
    }
    let mut frac: String = frac.chars().take(max_dec).collect();
    while frac.len() > min_dec && frac.ends_with('0') {
        frac.pop();
    }
    while frac.len() < min_dec {
        frac.push('0');
    }
    let int = int.trim_start_matches('0');
    let int = if int.is_empty() { "0" } else { int };
    let mut grouped = String::with_capacity(int.len() + int.len() / 3);
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(ch);
    }
    let mut out = String::new();
    let is_zero = grouped == "0" && frac.bytes().all(|b| b == b'0');
    if neg && !is_zero {
        out.push('-');
    }
    out.push_str(&grouped);
    if !frac.is_empty() {
        out.push(',');
        out.push_str(&frac);
    }
    out
}

/// Para tutarı: en az 2, en fazla 6 ondalık.
pub fn fmt_money(s: &str) -> String {
    fmt_num(s, 2, 6)
}

/// Tutar + para birimi etiketi ("1.234,50 TL").
pub fn money(s: &str, cur: &str) -> String {
    if s.trim().is_empty() {
        return String::new();
    }
    format!("{} {}", fmt_money(s), currency_label(cur))
}

pub fn is_zero(s: &str) -> bool {
    let t = s.trim();
    t.is_empty() || t.bytes().all(|b| matches!(b, b'0' | b'.' | b'-' | b'+'))
}

pub fn currency_label(c: &str) -> &str {
    match c {
        "TRY" | "TRL" | "" => "TL",
        o => o,
    }
}

/// "2026-11-26" -> "26-11-2026" (GİB gösterim biçimi).
pub fn fmt_date(s: &str) -> String {
    let t = s.trim();
    let d = t.get(..10).unwrap_or(t);
    let p: Vec<&str> = d.split('-').collect();
    if p.len() == 3 && p[0].len() == 4 && p[1].len() == 2 && p[2].len() == 2 {
        format!("{}-{}-{}", p[2], p[1], p[0])
    } else {
        t.to_string()
    }
}

pub fn fmt_time(s: &str) -> String {
    let t = s.trim();
    t.get(..8)
        .filter(|x| x.as_bytes().get(2) == Some(&b':'))
        .unwrap_or(t)
        .to_string()
}

/// UN/ECE birim kodu -> okunabilir birim.
pub fn unit_label(code: &str) -> String {
    match code {
        "C62" | "NIU" | "EA" => "Adet",
        "KGM" => "Kg",
        "GRM" => "Gr",
        "TNE" => "Ton",
        "LTR" => "Lt",
        "MTR" => "m",
        "CMT" => "cm",
        "MMT" => "mm",
        "KMT" => "km",
        "MTK" => "m²",
        "MTQ" => "m³",
        "PA" | "PK" => "Paket",
        "BX" => "Kutu",
        "SET" => "Set",
        "PR" => "Çift",
        "DAY" => "Gün",
        "MON" => "Ay",
        "ANN" => "Yıl",
        "HUR" => "Saat",
        "MIN" => "Dk",
        "KWH" => "kWh",
        "MWH" => "MWh",
        "RM" => "Top",
        "CT" => "Karton",
        "D61" => "Dk",
        "" => "",
        o => o,
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        assert_eq!(fmt_money("1234567.5"), "1.234.567,50");
        assert_eq!(fmt_money("0"), "0,00");
        assert_eq!(fmt_money("-12.345"), "-12,345");
        assert_eq!(fmt_money("100.000000"), "100,00");
        assert_eq!(fmt_num("2.0000", 0, 4), "2");
        assert_eq!(fmt_num("0.125", 0, 4), "0,125");
        assert_eq!(fmt_num("999", 2, 2), "999,00");
        assert_eq!(fmt_num("abc", 2, 2), "abc");
    }

    #[test]
    fn dates() {
        assert_eq!(fmt_date("2026-11-26"), "26-11-2026");
        assert_eq!(fmt_date("2026-11-26+03:00"), "26-11-2026");
        assert_eq!(fmt_time("14:30:05.000"), "14:30:05");
    }
}
