# Değişiklik günlüğü

Bu projedeki önemli değişiklikler burada tutulur. Sürüm numaraları [SemVer](https://semver.org/lang/tr/)
kurallarını izler.

## [0.2.0] - 2026-12-24

> [!WARNING]
> **Windows dosyaları 25.12.2026'da yenilendi.** İlk yayımlanan `0.2.0` Windows programları açılışta çöküyordu.
> Daha önce indirdiyseniz yeniden indirin; sürüm numarası aynıdır.

Linux arayüzünün sistem gereksinimi değişti ve bütün bağımlılıklar güncellendi.

### Değişenler

- **Linux arayüzü artık glibc 2.35 ve üstünü ister:** Pardus 23, Ubuntu 22.04 LTS, Debian 12 ve sonrası.
  Pardus 21, Ubuntu 20.04 ve Debian 11 üzerinde açılmaz. Komut satırı aracı statiktir ve bundan etkilenmez.
- Bütün bağımlılıklar son sürümlerine güncellendi (arayüz: egui 0.38.1). Geri çekilmiş `serde` 1.0.229 ve
  `pin-project-lite` 0.2.18 sürümleri artık kullanılmıyor.
- Linux arayüzünün derlenmesinde zig artık kullanılmadığı için lisans bildirimi kaldırıldı.
- Yayımlanmadan önce Windows programlarının ek DLL istemediği denetlenir.

## [0.1.6] - 2026-12-22

Yalnız lisans dosyasında değişiklik var; programın davranışı 0.1.5 ile aynıdır.

### Değişenler

- `LISANSLAR.txt` sadeleşti: her pakette yalnız o programa ait bildirimler var.
- Linux arayüzünün paketine zig lisans bildirimi eklendi.

## [0.1.5] - 2026-12-22

Linux programı daha eski dağıtımlarda da açılır; indirme paketleri sadeleşti.

### Değişenler

- Linux arayüzü artık glibc 2.31 ve üstünde açılır; 0.1.4 paketi glibc 2.43 istiyordu.
- Linux komut satırı aracı statik derlenir, sistemin glibc sürümünden bağımsızdır.
- İndirme paketlerinde yalnız program ve `LISANSLAR.txt` bulunur; arşivden iç klasör çıkmaz.
- Komut satırı aracı `belgegoz-cli` ayrı indirilir.

## [0.1.4] - 2026-12-22

Süzme ve toplamlar, mükellef seçimi ve tek PDF kaydı içerir.

### Eklenenler

- README'nin başında Linux ve Windows indirme düğmeleri.
- Belge listesinde sıralama (tarih, gönderen, tutar, belge numarası) ve aya göre süzme.
- Ekranda görünen belgelerin matrah, KDV ve ödenecek tutar alt toplamı; para birimleri ve iadeler ayrıdır.
- Mükellef seçimi: yalnız o mükellefin belgeleri gösterilir; alış ve satış ayrı toplanır ve süzülür.
  Nihai tüketicilerde kullanılan ortak kimlikler (ör. 11111111111) mükellef sayılmaz.
- Görünen belgeler tek PDF dosyası olarak kaydedilebilir.
- Alt durum çubuğundaki bildirimler daha büyük ve okunaklı.
- Listede belge varken yenileri açılınca eklensin mi, liste temizlensin mi diye sorulur.
- Dosya yükleme ve toplu PDF kaydetme arka planda yapılır, ilerleme durum çubuğunda görünür.

### Değişenler

- Liste süzülmüşken toplu kaydetme yalnız görünen belgeleri kaydeder.

### Düzeltilenler

- Bir kalemde birden fazla iskonto/artırım varsa yalnız ilki gösteriliyordu.
- Nota gömülü görsel verisi metin olarak basılıyor, belge gereksiz sayfalar tutuyordu.
- Makbuzda kesintiler dar sütunda okunması güç biçimde bölünüyordu.
- Arama sonrası sağdaki sayfa listede olmayan bir belgede kalıyordu; o belge kaydedilip yazdırılabiliyordu.
- Uzun vergi adı toplam tablosundan taşıyordu.
- windows-1254 belgelerde €, eğik tırnak ve uzun çizgi kayboluyordu.
- Karekodda okunamayan tutar 0 yazılıyordu; artık boş bırakılır. Makbuzda olmayan kesintiler "-0.00"
  yerine "0.00" yazılır.

## [0.1.3] - 2026-12-17

### Eklenenler

- "Hakkında" penceresi: sürüm, lisans ve proje sayfasının bağlantısı. Açılış ekranındaki ve belge listesinin
  altındaki düğmeyle açılır. Bağlantı yalnızca tıklanınca tarayıcıda açılır.

## [0.1.2] - 2026-12-17

Sayfa taşması ve dosya güvenliği düzeltmeleri içerir.

### Düzeltilenler

- Uzun belge bilgisi tablosu, taraf bilgisi, toplam tablosu ve kalem satırları artık sayfanın dışına
  taşmıyor, sonraki sayfada sürüyor. Önceden ör. çok sayıda irsaliye numarası olan faturada bilgi kayboluyordu.
- Karekod içeriğinde satır sonu gibi denetim karakterleri kaçışlanıyor.

### Güvenlik

- 50 MB'tan büyük dosyalar okunmuyor.
- Boru dosyaları okunmuyor. Boru (named pipe), diskte dosya gibi görünen ama veri saklamayan, bir programın
  yazdığını diğerine aktaran bir kanaldır; yazan yoksa okuyan program süresiz bekler ve donar.
- Aygıt dosyaları okunmuyor. Aygıt dosyası, donanımı ya da sistem kaynağını dosya gibi gösteren özel bir
  dosyadır; ör. Linux'taki `/dev/zero` hiç bitmeyen veri üretir ve belleği doldurur.
- Yeni PDF adı seçilirken dosya tek adımda oluşturuluyor; araya giren bir dosya veya bağın üzerine yazılmıyor.
- UBL 2 ad alanında olmayan XML'ler belge olarak kabul edilmiyor.

### Bilinmesi gerekenler

- UBL 2 ad alanı eksik ya da farklı olan belgeler artık açılmaz.
- Windows programları gerçek bir Windows bilgisayarda henüz denenmedi.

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
