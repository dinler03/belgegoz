// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Belge listesi: arama katlaması, dönem, sıralama ve alt toplamlar.
//! Tutarlar kayan nokta yerine milyonda birlik tam sayı olarak toplanır.

use crate::fmt::{self, currency_label};
use crate::gib::{is_vat, tax_id};
use crate::model::{DocKind, Invoice};
use std::cmp::Ordering;
use std::collections::BTreeMap;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    #[default]
    Date,
    Sender,
    Amount,
    Number,
}

/// İşlemin mükellefe göre yönü. İade belgesi, iade edilen asıl işlemin yönünü taşır.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Direction {
    Sale,
    Purchase,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Sum {
    /// None: mükellef seçilmedi ya da belgede adı geçmiyor.
    pub direction: Option<Direction>,
    pub currency: String,
    pub returns: bool,
    pub count: usize,
    pub base: i128,
    pub vat: i128,
    pub payable: i128,
}

#[derive(Default, Debug)]
pub struct Summary {
    /// Yön ve para birimi başına; iadeler ayrı satırdır.
    pub sums: Vec<Sum>,
    pub despatches: usize,
    pub unreadable: usize,
}

/// Türkçe kurallarına uygun küçük harf (arama ve sıralama için).
pub fn fold(s: &str) -> String {
    folded(s).collect()
}

fn folded(s: &str) -> impl Iterator<Item = char> + '_ {
    s.chars()
        .map(|c| match c {
            'İ' => 'i',
            'I' => 'ı',
            o => o,
        })
        .flat_map(char::to_lowercase)
}

/// Harfler Türk alfabesindeki sırasıyla, diğer karakterler onlardan önce.
fn rank(c: char) -> u32 {
    const ALPHABET: &str = "abcçdefgğhıijklmnoöpqrsştuüvwxyz";
    match ALPHABET.chars().position(|a| a == c) {
        Some(i) => 0x11_0000 + i as u32,
        None => c as u32,
    }
}

/// "-1234.5" -> -1_234_500_000. Okunamayan ya da aşırı büyük tutar None döner.
pub fn parse_amount(s: &str) -> Option<i128> {
    let t = s.trim();
    let (sign, body) = match t.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, t.strip_prefix('+').unwrap_or(t)),
    };
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    let digits = |x: &str| x.bytes().all(|b| b.is_ascii_digit());
    if !digits(int) || !digits(frac) || (int.is_empty() && frac.is_empty()) || int.len() > 18 {
        return None;
    }
    let micro = int
        .bytes()
        .chain(frac.bytes().chain(std::iter::repeat(b'0')).take(6))
        .fold(0i128, |v, b| v * 10 + i128::from(b - b'0'));
    Some(sign * micro)
}

/// Ekranda gösterim: iki ondalık (fazlası yarımdan yukarı yuvarlanır).
pub fn format_amount(v: i128) -> String {
    let cents = (v.unsigned_abs() + 5_000) / 10_000;
    let sign = if v < 0 { "-" } else { "" };
    fmt::fmt_money(&format!("{sign}{}.{:02}", cents / 100, cents % 100))
}

/// "2026-11-26" -> "2026-11".
pub fn month_of(date: &str) -> Option<&str> {
    let t = date.trim();
    let m = t.get(..7)?;
    let b = m.as_bytes();
    let ok = b[..4].iter().all(u8::is_ascii_digit) && b[4] == b'-' && b[5..].iter().all(u8::is_ascii_digit);
    ok.then_some(m)
}

/// "2026-11" -> "Kasım 2026".
pub fn month_label(month: &str) -> String {
    const NAMES: [&str; 12] = [
        "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım", "Aralık",
    ];
    month
        .split_once('-')
        .and_then(|(y, m)| {
            let name = NAMES.get(m.parse::<usize>().ok()?.checked_sub(1)?)?;
            Some(format!("{name} {y}"))
        })
        .unwrap_or_else(|| month.to_string())
}

/// Küçükten büyüğe karşılaştırma. Tutarda para birimleri karışmaz.
pub fn compare(a: &Invoice, b: &Invoice, by: SortBy) -> Ordering {
    match by {
        SortBy::Date => (&a.issue_date, &a.issue_time).cmp(&(&b.issue_date, &b.issue_time)),
        SortBy::Sender => folded(a.supplier.display_name())
            .map(rank)
            .cmp(folded(b.supplier.display_name()).map(rank)),
        SortBy::Amount => (currency_label(&a.currency), parse_amount(&a.totals.payable))
            .cmp(&(currency_label(&b.currency), parse_amount(&b.totals.payable))),
        SortBy::Number => a.id.cmp(&b.id),
    }
}

fn is_return(inv: &Invoice) -> bool {
    inv.type_code.to_uppercase().replace('İ', "I").contains("IADE")
}

/// Belge `own` (VKN/TCKN) için satış mı alış mı. Faturayı ve serbest meslek makbuzunu düzenleyen
/// satandır; müstahsil makbuzunu düzenleyen ise malı alandır.
pub fn direction(inv: &Invoice, own: &str) -> Option<Direction> {
    let issued = if tax_id(&inv.supplier) == own {
        true
    } else if tax_id(&inv.customer) == own {
        false
    } else {
        return None;
    };
    let producer_receipt = inv.kind == DocKind::CreditNote && !inv.is_smm();
    // İade belgesini karşı taraf keser.
    Some(if issued ^ producer_receipt ^ is_return(inv) {
        Direction::Sale
    } else {
        Direction::Purchase
    })
}

/// GİB'de nihai tüketici ve yurt dışı alıcılar için ortak kullanılan kimlikler (hep 1 ya da hep 2);
/// tek bir kişiyi göstermez.
fn is_shared_id(id: &str) -> bool {
    matches!(id.len(), 10 | 11) && (id.bytes().all(|b| b == b'1') || id.bytes().all(|b| b == b'2'))
}

/// Belgelerde geçen taraflar (VKN/TCKN, ad, belge sayısı); en sık geçen önce.
pub fn parties<'a>(docs: impl IntoIterator<Item = &'a Invoice>) -> Vec<(String, String, usize)> {
    let mut seen: BTreeMap<&str, (&str, usize)> = BTreeMap::new();
    for inv in docs {
        let (from, to) = (tax_id(&inv.supplier), tax_id(&inv.customer));
        for (id, party) in [(from, &inv.supplier), (to, &inv.customer)] {
            // Aynı belgede iki tarafta geçen kimlik bir kez sayılır.
            if id.is_empty() || is_shared_id(id) || (std::ptr::eq(party, &inv.customer) && from == to) {
                continue;
            }
            seen.entry(id).or_insert((party.display_name(), 0)).1 += 1;
        }
    }
    let mut out: Vec<_> = seen
        .into_iter()
        .map(|(id, (name, n))| (id.to_string(), name.to_string(), n))
        .collect();
    out.sort_by_key(|p| std::cmp::Reverse(p.2));
    out
}

/// `own` belgenin satıcısı ya da alıcısı mı?
pub fn involves(inv: &Invoice, own: &str) -> bool {
    tax_id(&inv.supplier) == own || tax_id(&inv.customer) == own
}

/// Mükellef tahmini: en az iki belgenin hepsinde geçen tek taraf.
pub fn likely_own<'a>(docs: impl IntoIterator<Item = &'a Invoice>) -> Option<String> {
    let docs: Vec<_> = docs.into_iter().collect();
    let parties = parties(docs.iter().copied());
    let (id, _, count) = parties.first()?;
    let tied = parties.get(1).is_some_and(|p| p.2 == *count);
    // Aynı iki taraf arasındaki belgelerde kimin mükellef olduğu bilinemez.
    (*count >= 2 && *count == docs.len() && !tied).then(|| id.clone())
}

/// (matrah, KDV, ödenecek); biri okunamazsa belge toplama hiç katılmaz.
fn amounts(inv: &Invoice) -> Option<(i128, i128, i128)> {
    let payable = parse_amount(&inv.totals.payable)?;
    let (mut base, mut vat) = (0, 0);
    for s in inv.tax_subtotals.iter().filter(|s| is_vat(s)) {
        base += parse_amount(&s.taxable)?;
        vat += parse_amount(&s.amount)?;
    }
    Some((base, vat, payable))
}

pub fn summarize<'a>(docs: impl IntoIterator<Item = &'a Invoice>, own: Option<&str>) -> Summary {
    let mut out = Summary::default();
    for inv in docs {
        if inv.kind == DocKind::Despatch {
            out.despatches += 1;
            continue;
        }
        let Some((base, vat, payable)) = amounts(inv) else {
            out.unreadable += 1;
            continue;
        };
        let currency = currency_label(&inv.currency);
        let returns = is_return(inv);
        let direction = own.and_then(|own| direction(inv, own));
        // Satışlar, alışlar, sonra yönü bilinmeyenler.
        let order = |d: Option<Direction>| (d.is_none(), d);
        let at = match out.sums.binary_search_by(|s| {
            (order(s.direction), s.currency.as_str(), s.returns).cmp(&(order(direction), currency, returns))
        }) {
            Ok(at) => at,
            Err(at) => {
                out.sums.insert(
                    at,
                    Sum {
                        direction,
                        currency: currency.into(),
                        returns,
                        ..Default::default()
                    },
                );
                at
            }
        };
        let sum = &mut out.sums[at];
        sum.count += 1;
        sum.base += base;
        sum.vat += vat;
        sum.payable += payable;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TaxSub;

    fn doc(date: &str, sender: &str, payable: &str) -> Invoice {
        let mut i = Invoice {
            issue_date: date.into(),
            currency: "TRY".into(),
            ..Default::default()
        };
        i.supplier.name = sender.into();
        i.totals.payable = payable.into();
        i
    }

    fn tax(code: &str, taxable: &str, amount: &str) -> TaxSub {
        TaxSub {
            code: code.into(),
            taxable: taxable.into(),
            amount: amount.into(),
            ..Default::default()
        }
    }

    #[test]
    fn amounts_are_exact() {
        assert_eq!(parse_amount("0.1"), Some(100_000));
        assert_eq!(parse_amount("-12"), Some(-12_000_000));
        assert_eq!(parse_amount(" 1252.00 "), Some(1_252_000_000));
        assert_eq!(parse_amount(""), None);
        assert_eq!(parse_amount("1,5"), None);
        assert_eq!(parse_amount("1234567890123456789"), None);
        assert_eq!(format_amount(100_000 + 200_000), "0,30");
        assert_eq!(format_amount(-1_234_500_000), "-1.234,50");
    }

    #[test]
    fn months() {
        assert_eq!(month_of("2026-11-26+03:00"), Some("2026-11"));
        assert_eq!(month_of("26.11.2026"), None);
        assert_eq!(month_label("2026-11"), "Kasım 2026");
    }

    #[test]
    fn sorting() {
        let a = doc("2026-01-05", "Çınar", "90.00");
        let b = doc("2026-02-01", "Demir", "100.00");
        assert_eq!(compare(&a, &b, SortBy::Date), Ordering::Less);
        // Türk alfabesinde Ç, D'den önce gelir.
        assert_eq!(compare(&a, &b, SortBy::Sender), Ordering::Less);
        // Metin olarak değil sayı olarak karşılaştırılır.
        assert_eq!(compare(&a, &b, SortBy::Amount), Ordering::Less);
        let (mut x, mut y) = (a.clone(), b.clone());
        x.id = "ABC2026000000002".into();
        y.id = "ABC2026000000001".into();
        assert_eq!(compare(&x, &y, SortBy::Number), Ordering::Greater);
    }

    #[test]
    fn totals_keep_currencies_and_returns_apart() {
        let mut sale = doc("2026-11-01", "A", "1195.00");
        sale.tax_subtotals = vec![
            tax("0015", "1000.00", "200.00"),
            tax("0015", "100.00", "10.00"),
            tax("0071", "50.00", "5.00"),
        ];
        let mut usd = doc("2026-11-02", "B", "10.00");
        usd.currency = "USD".into();
        let mut back = doc("2026-11-03", "C", "120.00");
        back.type_code = "IADE".into();
        let mut despatch = doc("2026-11-04", "D", "");
        despatch.kind = DocKind::Despatch;
        let broken = doc("2026-11-05", "E", "yok");

        let s = summarize([&sale, &usd, &back, &despatch, &broken], None);
        assert_eq!(s.despatches, 1);
        assert_eq!(s.unreadable, 1);
        assert_eq!(
            s.sums,
            vec![
                Sum {
                    direction: None,
                    currency: "TL".into(),
                    returns: false,
                    count: 1,
                    base: 1_100_000_000,
                    vat: 210_000_000,
                    payable: 1_195_000_000
                },
                Sum {
                    direction: None,
                    currency: "TL".into(),
                    returns: true,
                    count: 1,
                    base: 0,
                    vat: 0,
                    payable: 120_000_000
                },
                Sum {
                    direction: None,
                    currency: "USD".into(),
                    returns: false,
                    count: 1,
                    base: 0,
                    vat: 0,
                    payable: 10_000_000
                },
            ]
        );
    }

    fn between(kind: DocKind, supplier: &str, customer: &str) -> Invoice {
        let mut i = doc("2026-11-01", supplier, "10.00");
        i.kind = kind;
        i.supplier.ids = vec![("VKN".into(), supplier.into())];
        i.customer.ids = vec![("TCKN".into(), customer.into())];
        i.customer.name = customer.into();
        i
    }

    #[test]
    fn direction_is_seen_from_the_taxpayer() {
        use Direction::{Purchase, Sale};
        assert_eq!(direction(&between(DocKind::Invoice, "1", "2"), "1"), Some(Sale));
        assert_eq!(direction(&between(DocKind::Invoice, "2", "1"), "1"), Some(Purchase));
        // Müstahsil makbuzunu düzenleyen malı alandır.
        assert_eq!(direction(&between(DocKind::CreditNote, "1", "2"), "1"), Some(Purchase));
        assert_eq!(direction(&between(DocKind::CreditNote, "2", "1"), "1"), Some(Sale));
        let mut smm = between(DocKind::CreditNote, "1", "2");
        smm.type_code = "SERBESTMESLEKMAKBUZU".into();
        assert_eq!(direction(&smm, "1"), Some(Sale));
        // Kestiğim iade faturası alışımın iadesidir.
        let mut back = between(DocKind::Invoice, "1", "2");
        back.type_code = "IADE".into();
        assert_eq!(direction(&back, "1"), Some(Purchase));
        assert_eq!(direction(&between(DocKind::Invoice, "2", "3"), "1"), None);
    }

    #[test]
    fn taxpayer_is_guessed_only_when_unambiguous() {
        let a = between(DocKind::Invoice, "1", "2");
        let b = between(DocKind::Invoice, "3", "1");
        assert_eq!(likely_own([&a, &b]), Some("1".into()));
        // Tek belgede iki taraf eşit olasıdır.
        assert_eq!(likely_own([&a]), None);
        assert_eq!(likely_own([&a, &a]), None);
        // Seçim listeyi süzdüğü için, bir belgeyi bile gizleyecek tahmin yapılmaz.
        let other = between(DocKind::Invoice, "4", "5");
        assert_eq!(likely_own([&a, &b, &other]), None);
        let p = parties([&a, &b]);
        assert_eq!((p[0].0.as_str(), p.len()), ("1", 3));
    }

    #[test]
    fn shared_ids_are_not_taxpayers() {
        // Nihai tüketici ve yurt dışı alıcılar ortak kimlik kullanır.
        for shared in ["11111111111", "2222222222", "1111111111", "22222222222"] {
            let a = between(DocKind::Invoice, "9", shared);
            let b = between(DocKind::Invoice, "9", shared);
            assert_eq!(parties([&a, &b]).len(), 1, "{shared}");
            assert_eq!(likely_own([&a, &b]), Some("9".into()), "{shared}");
        }
        let real = between(DocKind::Invoice, "9", "22222222220");
        assert_eq!(parties([&real]).len(), 2);
    }

    #[test]
    fn sales_and_purchases_are_totalled_apart() {
        let sale = between(DocKind::Invoice, "1", "2");
        let buy = between(DocKind::Invoice, "2", "1");
        let receipt = between(DocKind::CreditNote, "1", "4");
        let s = summarize([&sale, &buy, &receipt], Some("1"));
        let got: Vec<_> = s.sums.iter().map(|x| (x.direction, x.count, x.payable)).collect();
        assert_eq!(
            got,
            [
                (Some(Direction::Sale), 1, 10_000_000),
                (Some(Direction::Purchase), 2, 20_000_000)
            ]
        );
    }
}
