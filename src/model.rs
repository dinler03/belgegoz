// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Fatura veri modeli. Tutarlar XML'deki ondalık metin olarak tutulur (kayıpsız).

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocKind {
    #[default]
    Invoice,
    /// e-Müstahsil / e-SMM makbuzları (UBL CreditNote)
    CreditNote,
    /// e-İrsaliye (UBL DespatchAdvice)
    Despatch,
}

#[derive(Default, Debug, Clone)]
pub struct Party {
    pub name: String,
    /// Gerçek kişi ise ad + soyad.
    pub person: String,
    /// (şema, değer): VKN, TCKN, MERSISNO, TICARETSICILNO ...
    pub ids: Vec<(String, String)>,
    pub address: Vec<String>,
    pub tax_office: String,
    pub phone: String,
    pub email: String,
    pub web: String,
}

impl Party {
    pub fn display_name(&self) -> &str {
        if !self.name.is_empty() {
            &self.name
        } else {
            &self.person
        }
    }
}

#[derive(Default, Debug, Clone)]
pub struct Line {
    pub id: String,
    pub name: String,
    pub description: String,
    pub seller_code: String,
    pub buyer_code: String,
    pub note: String,
    pub qty: String,
    pub unit_code: String,
    pub unit_price: String,
    pub line_amount: String,
    /// İskonto (false) / artırım (true) bilgisi.
    pub allowances: Vec<Allowance>,
    pub vat_percent: String,
    pub vat_amount: String,
    /// KDV dışı vergiler (ÖTV, ÖİV...): (ad, tutar)
    pub other_taxes: Vec<(String, String)>,
}

#[derive(Default, Debug, Clone)]
pub struct Allowance {
    pub is_charge: bool,
    pub rate_percent: String,
    pub amount: String,
}

#[derive(Default, Debug, Clone)]
pub struct TaxSub {
    pub name: String,
    pub code: String,
    pub percent: String,
    pub taxable: String,
    pub amount: String,
    pub reason: String,
}

#[derive(Default, Debug, Clone)]
pub struct Totals {
    pub line_ext: String,
    pub tax_incl: String,
    pub allowance: String,
    pub charge: String,
    pub rounding: String,
    pub payable: String,
}

#[derive(Default, Debug, Clone)]
pub struct Despatch {
    pub date: String,
    pub time: String,
    pub carrier_id: String,
    pub plate: String,
}

#[derive(Default, Debug, Clone)]
pub struct Invoice {
    pub kind: DocKind,
    pub customization_id: String,
    /// Karekod için irsaliye sevk bilgileri (XML'deki ham değerler).
    pub despatch: Despatch,
    /// Belgeye özgü ek bilgi satırları (ör. irsaliyede plaka, şoför).
    pub extra_info: Vec<(String, String)>,
    pub id: String,
    pub uuid: String,
    pub issue_date: String,
    pub issue_time: String,
    pub type_code: String,
    pub profile_id: String,
    pub currency: String,
    pub exchange_rate: String,
    pub notes: Vec<String>,
    pub order_ref: Option<(String, String)>,
    pub despatch_refs: Vec<(String, String)>,
    pub due_date: String,
    pub payment_info: Vec<String>,
    pub supplier: Party,
    pub customer: Party,
    pub lines: Vec<Line>,
    pub tax_subtotals: Vec<TaxSub>,
    pub withholding: Vec<TaxSub>,
    pub totals: Totals,
}

impl Invoice {
    pub(crate) fn is_smm(&self) -> bool {
        self.type_code.to_uppercase().contains("SERBESTMESLEK")
    }

    /// Başlıkta büyük harfli gösterim.
    pub fn title_upper(&self) -> &'static str {
        match self.kind {
            _ if self.is_smm() => "e-SERBEST MESLEK MAKBUZU",
            DocKind::Invoice if self.is_earsiv() => "e-ARŞİV FATURA",
            DocKind::Invoice => "e-FATURA",
            DocKind::CreditNote => "e-MÜSTAHSİL MAKBUZU",
            DocKind::Despatch => "e-İRSALİYE",
        }
    }

    pub fn kind_label(&self) -> &'static str {
        match self.kind {
            _ if self.is_smm() => "e-Serbest Meslek Makbuzu",
            DocKind::Invoice if self.is_earsiv() => "e-Arşiv Fatura",
            DocKind::Invoice => "e-Fatura",
            DocKind::CreditNote => "e-Müstahsil Makbuzu",
            DocKind::Despatch => "e-İrsaliye",
        }
    }

    /// "Fatura" / "Makbuz" / "İrsaliye" (etiket öneki).
    pub fn doc_word(&self) -> &'static str {
        match self.kind {
            DocKind::Invoice => "Fatura",
            DocKind::CreditNote => "Makbuz",
            DocKind::Despatch => "İrsaliye",
        }
    }

    pub fn customer_label(&self) -> &'static str {
        match self.kind {
            DocKind::Invoice if !self.is_smm() => "SAYIN",
            DocKind::Invoice => "MÜŞTERİ",
            DocKind::CreditNote if self.is_smm() => "MÜŞTERİ",
            DocKind::CreditNote => "MÜSTAHSİL",
            DocKind::Despatch => "TESLİM ALAN",
        }
    }

    /// Vergi satırı etiketi öneki (faturada "Hesaplanan KDV", makbuzda kesinti adı olduğu gibi).
    pub fn tax_prefix(&self) -> &'static str {
        if self.kind == DocKind::Invoice {
            "Hesaplanan "
        } else {
            ""
        }
    }

    pub fn has_prices(&self) -> bool {
        self.kind != DocKind::Despatch
    }

    pub fn is_earsiv(&self) -> bool {
        self.profile_id == "EARSIVFATURA"
    }
}
