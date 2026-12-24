# Katkıda bulunma

Hata bildirimi, öneri ve kod katkısı memnuniyetle karşılanır.

## Gerçek belge paylaşmayın

Fatura ve makbuzlar kişisel ve ticari veri içerir (TCKN/VKN, adres, IBAN, tutarlar). Issue, pull request
veya commit içine **gerçek belge, PDF çıktısı ya da ekran resmi eklemeyin**. Sorunu yeniden üreten en küçük
XML'i kurgusal verilerle hazırlayın; `samples/` altındaki dosyalar iyi bir başlangıçtır. `.gitignore`,
`samples/` dışındaki `.xml` dosyalarını ve bütün `.pdf` dosyalarını yok sayar.

## Geliştirme

```bash
cargo run --features gui --bin belgegoz -- samples
cargo run --bin belgegoz-cli -- samples -o /tmp/pdfler
```

CI aşağıdaki komutları Ubuntu 22.04 ve Windows üzerinde çalıştırır; ikisi de geçmeden pull request `main` dalına
birleştirilemez. Pull request açmadan önce şu üç komut temiz geçmelidir:

```bash
cargo fmt --check
cargo clippy --features gui --all-targets -- -D warnings
cargo test --features gui
```

## Kurallar

- Arayüz metinleri, belgeler ve kod açıklamaları Türkçedir.
- Yeni kaynak dosyaların başına şu iki satırı ekleyin:

  ```rust
  // SPDX-License-Identifier: GPL-3.0-or-later
  // Copyright (C) <yıl> <ad>
  ```

- Bağımlılık eklediyseniz veya güncellediyseniz `python3 tools/third_party_licenses.py` çalıştırın.
- `cargo deny check` bilinen güvenlik açıklarını ve lisansları `deny.toml` kurallarına göre denetler;
  `cargo audit --deny unsound --deny yanked` kilit dosyasındaki bütün paketleri tarar. Aynı denetimler,
  bağımlılıklar değişince ve haftada bir GitHub'da da yapılır. Araçlar ayrı kurulur:
  `cargo install --locked cargo-deny cargo-audit`. Ayrıca CodeQL kodu tarar; Dependabot haftalık güncellemeler ve
  güvenlik güncellemeleri için pull request açar.
- Görünüm değişikliklerinde GİB örnek şablonlarını ve Karekod Standardı Kılavuzu'nu esas alın.
- Uygulama ikonu `python3 assets/icon/make_icon.py` ile üretilir; PNG/ICO/SVG dosyalarını elle değiştirmeyin.
- Saygılı ve yapıcı bir dil kullanın; kişisel saldırı ve tacize izin verilmez.

## Lisans

Gönderdiğiniz katkılar projenin lisansı (GPL-3.0-or-later) altında yayımlanır.
