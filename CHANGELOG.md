# Değişiklik günlüğü

Bu projedeki önemli değişiklikler burada tutulur. Sürüm numaraları [SemVer](https://semver.org/lang/tr/)
kurallarını izler.

## [0.1.1] - 2026-12-16

Güvenlik düzeltmeleri içerir; 0.1.0 kullanıyorsanız güncelleyin.

### Güvenlik

- Windows'ta PDF açılırken komut kabuğu kullanılmıyor. 0.1.0'da özel hazırlanmış bir dosya adı, **Yazdır**
  veya `--open` kullanıldığında komut çalıştırabiliyordu.
- **Yazdır** kopyaları yalnız kullanıcıya açık bir geçici klasöre yazılıyor ve program kapanınca siliniyor.
  0.1.0'ın geçici klasörde bıraktığı `belgegoz-*.pdf` dosyalarını elle silebilirsiniz.

### Düzeltilenler

- `belgegoz-cli` aynı adlı mevcut PDF'in üzerine artık sormadan yazmıyor.
- Çok uzun tek bir sözcük içeren belgelerde yaşanan donma giderildi.

### Bilinmesi gerekenler

- Windows programları gerçek bir Windows bilgisayarda henüz denenmedi.

## [0.1.0] - 2026-12-16

İlk sürüm.

### Eklenenler

- e-Fatura, e-Arşiv Fatura, e-İrsaliye, e-Müstahsil Makbuzu ve e-SMM XML desteği.
- GİB görünüm düzeni: logo, karekod, ETTN, kalem tablosu, toplamlar ve notlar.
- Arayüz: klasör açma, arama, yakınlaştırma, PDF kaydetme, toplu PDF ve yazdırma.
- Komut satırı aracı `belgegoz-cli`.
- Linux ve Windows (x86-64) desteği.

### Bilinmesi gerekenler

- Windows programları gerçek bir Windows bilgisayarda henüz denenmedi.
- e-Müstahsil ve e-SMM resmi örneklerle denenmedi; diğer sınırlamalar README dosyasındadır.
- Bu program resmi bir GİB uygulaması değildir; hukuken geçerli belge imzalı XML dosyasıdır.
