// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! GİB görünüm kuralları: karekod içeriği (Karekod Standardı Kılavuzu 1.0) ve resmi logolar.

use crate::model::*;

pub fn logo(inv: &Invoice) -> Option<&'static [u8]> {
    match inv.kind {
        DocKind::Invoice if !inv.title_upper().contains("SERBEST") => Some(include_bytes!("../assets/gib-efatura.jpg")),
        DocKind::Despatch => Some(include_bytes!("../assets/gib-eirsaliye.jpg")),
        _ => None,
    }
}

fn tax_id(p: &Party) -> &str {
    p.ids
        .iter()
        .find(|(s, _)| s == "VKN" || s == "TCKN")
        .map(|(_, v)| v.as_str())
        .unwrap_or("")
}

fn num(s: &str) -> f64 {
    s.trim().parse().unwrap_or(0.0)
}

fn sum<'a>(it: impl Iterator<Item = &'a TaxSub>) -> f64 {
    it.map(|t| num(&t.amount)).sum()
}

fn is_vat(t: &TaxSub) -> bool {
    t.code == "0015" || t.name.to_uppercase().starts_with("KDV")
}

/// Belge türüne göre karekodda bulunması gereken JSON.
pub fn qr_json(inv: &Invoice) -> String {
    let mut f: Vec<(String, String)> = Vec::new();
    let mut add = |k: &str, v: &str| f.push((k.to_string(), v.trim().to_string()));
    let t = &inv.totals;
    let smm = inv.title_upper().contains("SERBEST");

    add("vkntckn", tax_id(&inv.supplier));
    add("avkntckn", tax_id(&inv.customer));
    if !smm {
        add("senaryo", &inv.profile_id);
        add("tip", &inv.type_code);
    }
    add("tarih", &inv.issue_date);
    add("no", &inv.id);
    add("ettn", &inv.uuid);

    if inv.kind == DocKind::Despatch {
        add("sevktarihi", &inv.despatch.date);
        add("sevkzamani", &inv.despatch.time);
        add("tasiyicivkn", &inv.despatch.carrier_id);
        add("plaka", &inv.despatch.plate);
    } else if smm {
        let gross = num(&t.line_ext);
        let vat = sum(inv.tax_subtotals.iter().filter(|s| is_vat(s)));
        let held = sum(inv.withholding.iter());
        let stopaj = sum(inv.tax_subtotals.iter().filter(|s| s.code == "0003"));
        add("parabirimi", &inv.currency);
        for (k, v) in [
            ("brutucret", gross),
            ("tahsilkdv", vat - held),
            ("kdvtevkifat", held),
            ("gvstopaj", stopaj),
            ("kdvtutari", vat),
            ("netucret", gross - stopaj),
        ] {
            add(k, &format!("{v:.2}"));
        }
        add("tahsilat", &t.payable);
    } else if inv.kind == DocKind::CreditNote {
        add("parabirimi", &inv.currency);
        add("malhizmettoplam", &t.line_ext);
        let by = |keys: &[&str]| {
            sum(inv.tax_subtotals.iter().filter(|s| {
                let n = s.name.to_uppercase();
                keys.iter().any(|k| n.contains(k) || s.code == *k)
            }))
        };
        for (k, keys) in [
            ("gvstopaj", &["0003", "STOPAJ"][..]),
            ("merafonu", &["MERA"][..]),
            ("borsatescilucreti", &["BORSA"][..]),
            ("sgkprimkesintisi", &["SGK", "BAĞ"][..]),
        ] {
            add(k, &format!("{:.2}", by(keys)));
        }
        add("odenecek", &t.payable);
    } else {
        add("parabirimi", &inv.currency);
        add("malhizmettoplam", &t.line_ext);
        for s in inv.tax_subtotals.iter().filter(|s| is_vat(s)) {
            let p = crate::fmt::fmt_num(&s.percent, 0, 2).replace(',', ".");
            add(&format!("kdvmatrah({p})"), &s.taxable);
            add(&format!("hesaplanankdv({p})"), &s.amount);
        }
        add("vergidahil", &t.tax_incl);
        add("odenecek", &t.payable);
    }

    let esc = |s: &str| -> String {
        s.chars()
            .map(|c| match c {
                '"' | '\\' => format!("\\{c}"),
                c if c.is_control() => format!("\\u{:04x}", u32::from(c)),
                c => c.to_string(),
            })
            .collect()
    };
    let body: Vec<String> = f
        .iter()
        .map(|(k, v)| format!("\"{}\":\"{}\"", esc(k), esc(v)))
        .collect();
    format!("{{{}}}", body.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_characters_are_escaped() {
        let xml = include_str!("../samples/ornek-fatura.xml").replace("ABC2026000000001", "A\n\tB");
        let q = qr_json(&crate::parser::parse(&xml).unwrap());
        assert!(!q.chars().any(char::is_control), "{q:?}");
        assert!(q.contains(r#""no":"A\u000a\u0009B""#), "{q}");
    }

    #[test]
    fn efatura_qr_fields() {
        let inv = crate::parser::parse(include_str!("../samples/ornek-fatura.xml")).unwrap();
        let q = qr_json(&inv);
        for part in [
            r#""vkntckn":"1234567890""#,
            r#""avkntckn":"11111111110""#,
            r#""senaryo":"TICARIFATURA""#,
            r#""kdvmatrah(20)":"860.00""#,
            r#""hesaplanankdv(10)":"20.00""#,
            r#""odenecek":"1252.00""#,
        ] {
            assert!(q.contains(part), "{part} yok: {q}");
        }
    }
}
