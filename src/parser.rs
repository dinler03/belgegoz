// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! UBL-TR (e-Fatura / e-Arşiv) XML ayrıştırıcı. Ad alanı öneklerinden bağımsız çalışır.

use crate::model::*;
use roxmltree::{Document, Node};

type N<'a, 'i> = Node<'a, 'i>;

fn local<'a>(n: N<'a, '_>) -> &'a str {
    n.tag_name().name()
}

fn child<'a, 'i>(n: N<'a, 'i>, name: &str) -> Option<N<'a, 'i>> {
    n.children().find(|c| c.is_element() && local(*c) == name)
}

fn children<'a, 'i, 'n>(n: N<'a, 'i>, name: &'n str) -> impl Iterator<Item = N<'a, 'i>> + 'n
where
    'a: 'n,
    'i: 'n,
{
    n.children().filter(move |c| c.is_element() && local(*c) == name)
}

fn path<'a, 'i>(n: N<'a, 'i>, p: &[&str]) -> Option<N<'a, 'i>> {
    let mut cur = n;
    for seg in p {
        cur = child(cur, seg)?;
    }
    Some(cur)
}

fn own_text(n: N) -> String {
    n.text().map(|t| t.trim().to_string()).unwrap_or_default()
}

/// `path` boyunca inen elemanın metni; yoksa boş.
fn txt(n: N, p: &[&str]) -> String {
    path(n, p).map(own_text).unwrap_or_default()
}

const UBL_NS: &str = "urn:oasis:names:specification:ubl:schema:xsd:";

/// Belgenin kök elemanını ve türünü bulur (zarf içinde de olabilir). Elemanın UBL 2 ad alanında
/// olması gerekir: ör. `Invoice` için `...:xsd:Invoice-2`.
fn find_root<'a, 'i>(doc: &'a Document<'i>) -> Option<(N<'a, 'i>, DocKind)> {
    doc.descendants().filter(|n| n.is_element()).find_map(|n| {
        let kind = match local(n) {
            "Invoice" => DocKind::Invoice,
            "CreditNote" => DocKind::CreditNote,
            "DespatchAdvice" => DocKind::Despatch,
            _ => return None,
        };
        let ns = n.tag_name().namespace()?.strip_prefix(UBL_NS)?;
        (ns.strip_suffix("-2")? == local(n)).then_some((n, kind))
    })
}

fn first_txt(n: N, names: &[&str]) -> String {
    names
        .iter()
        .map(|k| txt(n, &[k]))
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}

fn deep<'a, 'i>(n: N<'a, 'i>, name: &str) -> Option<N<'a, 'i>> {
    n.descendants().find(|d| d.is_element() && local(*d) == name)
}

fn person_name(p: N) -> String {
    ["FirstName", "MiddleName", "FamilyName"]
        .iter()
        .map(|k| txt(p, &[k]))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// İrsaliyeye özgü bilgiler: sevk tarihi, taşıyıcı, şoför, plaka, teslimat adresi.
fn despatch_extra(root: N) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    let Some(ship) = child(root, "Shipment") else { return v };
    let mut push = |k: &str, val: String| {
        if !val.trim().is_empty() {
            v.push((k.to_string(), val));
        }
    };
    if let Some(d) = deep(ship, "ActualDespatchDate") {
        let t = deep(ship, "ActualDespatchTime").map(own_text).unwrap_or_default();
        push(
            "Sevk Tarihi",
            format!("{} {}", crate::fmt::fmt_date(&own_text(d)), crate::fmt::fmt_time(&t))
                .trim()
                .to_string(),
        );
    }
    if let Some(c) = deep(ship, "CarrierParty") {
        push("Taşıyıcı", txt(c, &["PartyName", "Name"]));
    }
    if let Some(d) = deep(ship, "DriverPerson") {
        let id = txt(d, &["NationalityID"]);
        let n = person_name(d);
        push("Şoför", if id.is_empty() { n } else { format!("{n} ({id})") });
    }
    // Plaka: karayolu aracı kimliği ya da taşıma ekipmanı (dorse/araç) kimliği
    let plate = deep(ship, "LicensePlateID")
        .map(own_text)
        .or_else(|| deep(ship, "TransportEquipment").map(|e| txt(e, &["ID"])))
        .unwrap_or_default();
    push("Plaka", plate);
    if let Some(a) = deep(ship, "DeliveryAddress") {
        push("Teslimat Adresi", address_lines(a).join(", "));
    }
    v
}

pub const NOT_A_DOCUMENT: &str =
    "Desteklenen bir UBL belgesi değil (Invoice, CreditNote veya DespatchAdvice bekleniyor)";

pub fn parse(xml: &str) -> Result<Invoice, String> {
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let doc = Document::parse(xml).map_err(|e| format!("XML okunamadı: {e}"))?;
    let (root, kind) = find_root(&doc).ok_or(NOT_A_DOCUMENT)?;

    let mut inv = Invoice {
        kind,
        customization_id: txt(root, &["CustomizationID"]),
        id: txt(root, &["ID"]),
        uuid: txt(root, &["UUID"]),
        issue_date: txt(root, &["IssueDate"]),
        issue_time: txt(root, &["IssueTime"]),
        type_code: first_txt(
            root,
            &["InvoiceTypeCode", "CreditNoteTypeCode", "DespatchAdviceTypeCode"],
        ),
        profile_id: txt(root, &["ProfileID"]),
        currency: txt(root, &["DocumentCurrencyCode"]),
        due_date: txt(root, &["DueDate"]),
        ..Default::default()
    };

    inv.notes = children(root, "Note")
        .map(|n| strip_embedded(&own_text(n)))
        .filter(|s| !s.is_empty())
        .collect();

    if let Some(o) = child(root, "OrderReference") {
        inv.order_ref = Some((txt(o, &["ID"]), txt(o, &["IssueDate"])));
    }
    for d in children(root, "DespatchDocumentReference") {
        let id = txt(d, &["ID"]);
        if !id.is_empty() {
            inv.despatch_refs.push((id, txt(d, &["IssueDate"])));
        }
    }
    if let Some(r) = child(root, "PricingExchangeRate").or_else(|| child(root, "PaymentExchangeRate")) {
        inv.exchange_rate = txt(r, &["CalculationRate"]);
    }

    let pick = |names: &[&str]| names.iter().find_map(|k| child(root, k));
    if let Some(s) = pick(&["AccountingSupplierParty", "DespatchSupplierParty"]) {
        inv.supplier = parse_party(s);
    }
    if let Some(c) = pick(&["AccountingCustomerParty", "DeliveryCustomerParty", "BuyerCustomerParty"]) {
        inv.customer = parse_party(c);
    }
    if kind == DocKind::Despatch {
        inv.extra_info = despatch_extra(root);
        if let Some(ship) = child(root, "Shipment") {
            inv.despatch = Despatch {
                date: deep(ship, "ActualDespatchDate").map(own_text).unwrap_or_default(),
                time: deep(ship, "ActualDespatchTime").map(own_text).unwrap_or_default(),
                carrier_id: deep(ship, "CarrierParty")
                    .map(|c| txt(c, &["PartyIdentification", "ID"]))
                    .unwrap_or_default(),
                plate: deep(ship, "LicensePlateID")
                    .map(own_text)
                    .or_else(|| deep(ship, "TransportEquipment").map(|e| txt(e, &["ID"])))
                    .unwrap_or_default(),
            };
        }
    }

    for pm in children(root, "PaymentMeans") {
        let mut parts = Vec::new();
        let iban = txt(pm, &["PayeeFinancialAccount", "ID"]);
        if !iban.is_empty() {
            let bank = txt(pm, &["PayeeFinancialAccount", "Name"]);
            parts.push(if bank.is_empty() {
                format!("IBAN: {iban}")
            } else {
                format!("{bank} - IBAN: {iban}")
            });
        }
        let due = txt(pm, &["PaymentDueDate"]);
        if !due.is_empty() && inv.due_date.is_empty() {
            inv.due_date = due;
        }
        inv.payment_info.extend(parts);
    }

    for t in children(root, "TaxTotal") {
        inv.tax_subtotals.extend(parse_tax_subtotals(t));
    }
    for t in children(root, "WithholdingTaxTotal") {
        inv.withholding.extend(parse_tax_subtotals(t));
    }

    if let Some(m) = child(root, "LegalMonetaryTotal") {
        inv.totals = Totals {
            line_ext: txt(m, &["LineExtensionAmount"]),
            tax_incl: txt(m, &["TaxInclusiveAmount"]),
            allowance: txt(m, &["AllowanceTotalAmount"]),
            charge: txt(m, &["ChargeTotalAmount"]),
            rounding: txt(m, &["PayableRoundingAmount"]),
            payable: txt(m, &["PayableAmount"]),
        };
        if inv.currency.is_empty()
            && let Some(c) = child(m, "PayableAmount").and_then(|n| n.attribute("currencyID"))
        {
            inv.currency = c.to_string();
        }
    }

    inv.lines = root
        .children()
        .filter(|c| c.is_element() && matches!(local(*c), "InvoiceLine" | "CreditNoteLine" | "DespatchLine"))
        .map(parse_line)
        .collect();
    Ok(inv)
}

/// `data:...;base64,...` parçasının yeri; bir etiketin içindeyse etiketin tamamı.
fn embedded_span(s: &str) -> Option<(usize, usize)> {
    let base64 = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=');
    for (start, _) in s.match_indices("data:") {
        let header = &s[start + 5..];
        let Some(len) = header.find(";base64,") else { continue };
        if header[..len].contains(char::is_whitespace) {
            continue;
        }
        let mut end = start + 5 + len + ";base64,".len();
        let mut width = None;
        loop {
            let rest = &s[end..];
            let run = rest.find(|c| !base64(c)).unwrap_or(rest.len());
            end += run;
            // Satırlara bölünmüş veri aynı genişlikte sürer; daha kısa olan son satırdır.
            let width = *width.get_or_insert(run);
            let breaks = s[end..].len() - s[end..].trim_start_matches(['\r', '\n']).len();
            if breaks == 0 || run != width || !(40..=100).contains(&width) {
                break;
            }
            end += breaks;
        }
        if let Some(open) = s[..start].rfind('<')
            && !s[open..start].contains('>')
        {
            let close = s[end..].find('>').map_or(s.len(), |i| end + i + 1);
            return Some((open, close));
        }
        return Some((start, end));
    }
    None
}

/// Bazı entegratörler görselleri (kaşe, imza, logo) not içine `data:` adresi olarak koyar.
/// Yalnız bu veri çıkarılır; notun yazılı kısmı kalır.
fn strip_embedded(note: &str) -> String {
    let mut s = note.to_string();
    let mut removed = false;
    while let Some((start, mut end)) = embedded_span(&s) {
        if s[..start].ends_with(' ') && s[end..].starts_with(' ') {
            end += 1;
        }
        s.replace_range(start..end, "");
        removed = true;
    }
    if !removed {
        return s;
    }
    let s = s.trim();
    // Geriye yalnız "#GORSEL:" gibi bir etiket kaldıysa not boştur.
    if s.starts_with('#') && !s.contains(char::is_whitespace) {
        return String::new();
    }
    s.to_string()
}

fn parse_tax_subtotals(total: N) -> Vec<TaxSub> {
    children(total, "TaxSubtotal")
        .map(|ts| TaxSub {
            name: txt(ts, &["TaxCategory", "TaxScheme", "Name"]),
            code: txt(ts, &["TaxCategory", "TaxScheme", "TaxTypeCode"]),
            percent: txt(ts, &["Percent"]),
            taxable: txt(ts, &["TaxableAmount"]),
            amount: txt(ts, &["TaxAmount"]),
            reason: txt(ts, &["TaxCategory", "TaxExemptionReason"]),
        })
        .collect()
}

fn address_lines(a: N) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut l1: Vec<String> = Vec::new();
    for k in ["Room", "BlockName", "BuildingName", "StreetName"] {
        let v = txt(a, &[k]);
        if !v.is_empty() {
            l1.push(v);
        }
    }
    let no = txt(a, &["BuildingNumber"]);
    if !no.is_empty() {
        l1.push(format!("No: {no}"));
    }
    if !l1.is_empty() {
        out.push(l1.join(" "));
    }
    let district = txt(a, &["CitySubdivisionName"]);
    let city = txt(a, &["CityName"]);
    let zip = txt(a, &["PostalZone"]);
    let mut l2 = [zip, district]
        .iter()
        .filter(|s| !s.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    if !city.is_empty() {
        if !l2.is_empty() {
            l2.push_str(" / ");
        }
        l2.push_str(&city);
    }
    if !l2.is_empty() {
        out.push(l2);
    }
    let country = txt(a, &["Country", "Name"]);
    if !country.is_empty() {
        out.push(country);
    }
    out
}

fn parse_party(wrapper: N) -> Party {
    let p = child(wrapper, "Party").unwrap_or(wrapper);
    let mut party = Party {
        name: txt(p, &["PartyName", "Name"]),
        web: txt(p, &["WebsiteURI"]),
        tax_office: txt(p, &["PartyTaxScheme", "TaxScheme", "Name"]),
        phone: txt(p, &["Contact", "Telephone"]),
        email: txt(p, &["Contact", "ElectronicMail"]),
        ..Default::default()
    };

    for pi in children(p, "PartyIdentification") {
        if let Some(id) = child(pi, "ID") {
            let v = own_text(id);
            if !v.is_empty() {
                party.ids.push((id.attribute("schemeID").unwrap_or("").to_string(), v));
            }
        }
    }

    if let Some(person) = child(p, "Person") {
        let parts = [
            txt(person, &["FirstName"]),
            txt(person, &["MiddleName"]),
            txt(person, &["FamilyName"]),
        ];
        party.person = parts
            .iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
    }

    if let Some(a) = child(p, "PostalAddress") {
        party.address = address_lines(a);
    }
    party
}

fn parse_line(n: N) -> Line {
    let qty_node = ["InvoicedQuantity", "CreditedQuantity", "DeliveredQuantity"]
        .iter()
        .find_map(|k| child(n, k));
    let mut line = Line {
        id: txt(n, &["ID"]),
        name: txt(n, &["Item", "Name"]),
        description: txt(n, &["Item", "Description"]),
        seller_code: txt(n, &["Item", "SellersItemIdentification", "ID"]),
        buyer_code: txt(n, &["Item", "BuyersItemIdentification", "ID"]),
        note: strip_embedded(&txt(n, &["Note"])),
        qty: qty_node.map(own_text).unwrap_or_default(),
        unit_code: qty_node.and_then(|q| q.attribute("unitCode")).unwrap_or("").to_string(),
        unit_price: txt(n, &["Price", "PriceAmount"]),
        line_amount: txt(n, &["LineExtensionAmount"]),
        ..Default::default()
    };

    for ac in children(n, "AllowanceCharge") {
        let is_charge = txt(ac, &["ChargeIndicator"]).eq_ignore_ascii_case("true");
        let mult = txt(ac, &["MultiplierFactorNumeric"]);
        let rate = mult
            .parse::<f64>()
            .map(|m| format!("{:.4}", m * 100.0))
            .unwrap_or_default();
        line.allowances.push(Allowance {
            is_charge,
            rate_percent: rate,
            amount: txt(ac, &["Amount"]),
        });
    }

    for t in children(n, "TaxTotal") {
        for s in parse_tax_subtotals(t) {
            let is_vat = s.code == "0015" || s.name.to_uppercase().starts_with("KDV");
            if is_vat && line.vat_amount.is_empty() {
                line.vat_percent = s.percent;
                line.vat_amount = s.amount;
            } else {
                let label = if s.percent.is_empty() {
                    s.name
                } else {
                    format!("{} (%{})", s.name, crate::fmt::fmt_num(&s.percent, 0, 2))
                };
                line.other_taxes.push((label, s.amount));
            }
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const SAMPLE: &str = include_str!("../samples/ornek-fatura.xml");

    #[test]
    fn parses_sample() {
        let inv = parse(SAMPLE).unwrap();
        assert_eq!(inv.id, "ABC2026000000001");
        assert_eq!(inv.lines.len(), 3);
        assert_eq!(inv.supplier.display_name(), "ÖRNEK YAZILIM TİCARET ANONİM ŞİRKETİ");
        assert_eq!(inv.customer.display_name(), "Güler Şahin");
        assert_eq!(inv.totals.payable, "1252.00");
        assert_eq!(inv.lines[0].vat_percent, "20");
        assert_eq!(inv.lines[1].allowances.len(), 1);
    }

    #[test]
    fn parses_mustahsil() {
        let inv = parse(include_str!("../samples/ornek-mustahsil.xml")).unwrap();
        assert_eq!(inv.kind, DocKind::CreditNote);
        assert_eq!(inv.title_upper(), "e-MÜSTAHSİL MAKBUZU");
        assert_eq!(inv.customer.display_name(), "İsmail Çiftçi");
        assert_eq!(inv.lines[0].qty, "1000");
        assert_eq!(inv.totals.payable, "2480.00");
    }

    #[test]
    fn parses_despatch() {
        let inv = parse(include_str!("../samples/ornek-irsaliye.xml")).unwrap();
        assert_eq!(inv.kind, DocKind::Despatch);
        assert_eq!(inv.lines.len(), 2);
        assert_eq!(inv.lines[0].qty, "10");
        assert_eq!(inv.customer.display_name(), "ŞAHİN LOJİSTİK LTD. ŞTİ.");
        let get = |k: &str| inv.extra_info.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str());
        assert_eq!(get("Plaka"), Some("06 ABC 123"));
        assert_eq!(get("Şoför"), Some("Ömer Yıldız (33333333330)"));
        assert_eq!(get("Taşıyıcı"), Some("HIZLI NAKLİYAT A.Ş."));
    }

    #[test]
    fn rejects_documents_outside_ubl_namespace() {
        for xml in [
            "<foo><Invoice/></foo>",
            "<Invoice xmlns=\"urn:baska\"><ID>1</ID></Invoice>",
        ] {
            assert_eq!(parse(xml).unwrap_err(), NOT_A_DOCUMENT, "{xml}");
        }
    }

    #[test]
    fn finds_ubl_document_inside_envelope() {
        let inner = SAMPLE.split_once("?>").unwrap().1;
        let xml = format!("<zarf><Invoice/>{inner}</zarf>");
        assert_eq!(parse(&xml).unwrap().id, "ABC2026000000001");
    }

    #[test]
    fn rejects_non_invoice() {
        assert!(parse("<a><b/></a>").is_err());
        assert!(parse("not xml").is_err());
    }

    #[test]
    fn keeps_every_allowance_on_a_line() {
        let extra = "<cac:AllowanceCharge><cbc:ChargeIndicator>false</cbc:ChargeIndicator>\
                     <cbc:Amount>7.00</cbc:Amount></cac:AllowanceCharge>";
        let xml = SAMPLE.replacen("<cac:AllowanceCharge>", &format!("{extra}<cac:AllowanceCharge>"), 1);
        let amounts: Vec<String> = parse(&xml).unwrap().lines[1]
            .allowances
            .iter()
            .map(|a| a.amount.clone())
            .collect();
        assert_eq!(amounts, ["7.00", "40.00"]);
    }

    #[test]
    fn text_around_embedded_data_is_kept() {
        let wrapped = format!("{}\n{}\nQUJD", "A".repeat(76), "B".repeat(76));
        for (note, expected) in [
            (
                "Ödeme 30 gün data:image/png;base64,iVBOR+w0/KGg= içindedir",
                "Ödeme 30 gün içindedir".to_string(),
            ),
            (
                "Ödeme: 30 gün <img src=\"data:image/png;base64,iVBOR\" alt=\"\">",
                "Ödeme: 30 gün".to_string(),
            ),
            ("#GORSEL:data:image/jpeg;base64,/9j/4AAQ", String::new()),
            (&format!("Kaşe data:image/png;base64,{wrapped}"), "Kaşe".to_string()),
            (
                &format!("Kaşe data:image/png;base64,{0}\r\n{0}\r\nQUJD", "C".repeat(60)),
                "Kaşe".to_string(),
            ),
            (
                "data: alanı ve ;base64, sözcüğü",
                "data: alanı ve ;base64, sözcüğü".to_string(),
            ),
        ] {
            assert_eq!(strip_embedded(note), expected, "{note}");
        }
    }

    #[test]
    fn embedded_image_data_is_not_a_note() {
        let notes =
            "<cbc:Note>#GORSEL:data:image/jpeg;base64,/9j/4AAQSkZJRg</cbc:Note><cbc:Note>Teslim edildi</cbc:Note>";
        let xml = SAMPLE.replacen("<cbc:Note>", &format!("{notes}<cbc:Note>"), 1);
        let inv = parse(&xml).unwrap();
        assert!(inv.notes.iter().any(|n| n == "Teslim edildi"));
        assert!(!inv.notes.iter().any(|n| n.contains("base64")), "{:?}", inv.notes);
    }
}
