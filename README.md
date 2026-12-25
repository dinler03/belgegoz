# BelgeGöz

<p align="center">
  <a href="https://github.com/dinler03/belgegoz/releases/download/v0.2.0/belgegoz-v0.2.0-linux-x86_64.tar.gz"><img src="docs/indir-linux.svg" alt="Linux için indir" width="240" height="56"></a>
  <a href="https://github.com/dinler03/belgegoz/releases/download/v0.2.0/belgegoz-v0.2.0-windows-x86_64.zip"><img src="docs/indir-windows.svg" alt="Windows için indir" width="240" height="56"></a>
</p>

e-Fatura, e-Arşiv Fatura, e-İrsaliye, e-Müstahsil Makbuzu ve e-SMM (UBL-TR) XML dosyalarını GİB görünüm
düzeninde gösteren ve PDF'e çeviren hafif, hızlı bir masaüstü uygulaması. Rust ile yazılmıştır; Linux ve
Windows (x86-64) üzerinde çalışır.

![BelgeGöz arayüzü: solda süzgeçler, belge listesi ve alış / satış toplamları, sağda karekodlu e-Fatura görünümü](docs/ekran/arayuz.png)

*Ekran resimlerindeki firma, kişi ve numaraların tamamı kurgusal örnek veridir.*

## Özellikler

- **Klasör açma:** Bir klasördeki (en çok beş düzey alt klasör dahil) tüm XML belgeleri listelenir.
- **Arama:** Unvan, belge numarası, dosya adı, tarih veya tutara göre süzme; ok tuşlarıyla gezinme. Tarih
  listede göründüğü gibi (ör. `26-11-2026`), tutar para birimi olmadan (ör. `1.252,00`) yazılır.
- **Sıralama, dönem ve alt toplam:** Tarih, gönderen, tutar veya belge numarasına göre sıralama; aya göre
  süzme; ekranda görünen belgelerin matrah, KDV ve ödenecek tutar toplamı. Para birimleri ve iadeler ayrı
  toplanır, irsaliyeler toplama katılmaz.
- **Alış / satış:** Mükellef seçilince yalnız onun belgeleri gösterilir; alış ve satış ayrı toplanır ve süzülür.
  Boş listeye en az iki belge açılır ve hepsinde geçen tek taraf varsa mükellef kendiliğinden seçilir. Müstahsil makbuzunu
  düzenleyen için makbuz alıştır. İade faturası, iade edilen işlemin yönünde sayılır: kestiğiniz iade faturası
  alış iadesi, size kesilen satış iadesidir. Nihai tüketicilerde ve yurt dışı alıcılarda kullanılan ortak kimlikler
  (ör. 11111111111) mükellef sayılmaz.
- **GİB düzeni:** GİB logosu, karekod, ETTN, kalem tablosu, vergi kırılımları ve toplamlar.
- **PDF:** Seçili belgeyi ya da listede görünen belgeleri kaydetme; toplu kayıtta hepsi **tek PDF** dosyası veya
  ayrı ayrı dosyalar olur. Ekrandaki sayfa PDF ile aynıdır.
- **Komut satırı:** `belgegoz-cli` ile tek dosya ya da klasör toplu dönüştürme.
- **Çevrimdışı:** Belgeler bilgisayarınızda işlenir, internet bağlantısı gerekmez.

<p align="center">
  <img src="docs/ekran/ornek-fatura.png" alt="Örnek faturanın PDF çıktısı" width="480">
</p>

## Desteklenen belgeler

| Belge | UBL türü |
|---|---|
| e-Fatura, e-Arşiv Fatura | `Invoice` |
| e-Müstahsil Makbuzu, e-SMM | `CreditNote` (e-SMM `Invoice` olarak gelirse de okunur) |
| e-İrsaliye | `DespatchAdvice` |

`StandardBusinessDocument` zarfı içindeki belgeler ve UTF-8 / windows-1254 kodlu dosyalar okunur.

## Kurulum

Hazır programlar deponun [Releases](../../releases) bölümündedir. İsterseniz
[kaynaktan da derleyebilirsiniz](#kaynaktan-derleme).

- **Windows:** Zip dosyasını açın, `belgegoz.exe` dosyasını çift tıklayın. Program dijital olarak
  imzalı olmadığı için Windows "bilinmeyen yayıncı" uyarısı gösterebilir; **Ek bilgi → Yine de çalıştır** ile
  açabilirsiniz.
- **Linux:** Arşivi açın ve `./belgegoz` komutunu çalıştırın. Arayüz için OpenGL, dosya seçme
  pencereleri için `xdg-desktop-portal` (yoksa `zenity`), **Yazdır** ve `--open` için `xdg-open`
  (`xdg-utils` paketi) gerekir; masaüstü dağıtımlarında genellikle kuruludur.
  0.2.0'dan itibaren arayüz glibc 2.35 ve üstünü ister (ör. Pardus 23, Ubuntu 22.04,
  Debian 12 ve sonrası).
- **Komut satırı aracı:** `belgegoz-cli` aynı bölümden ayrı indirilir (`belgegoz-cli-…`). Linux
  sürümü statik derlenir, her x86-64 Linux'ta çalışır.

Linux'ta uygulama menüsüne eklemek için (`belgegoz` dosyasını açtığınız klasörde):

```bash
install -Dm755 belgegoz ~/.local/bin/belgegoz
mkdir -p ~/.local/share/icons/hicolor/scalable/apps ~/.local/share/applications
wget -O ~/.local/share/icons/hicolor/scalable/apps/belgegoz.svg https://raw.githubusercontent.com/dinler03/belgegoz/main/assets/icon/icon.svg
wget -O ~/.local/share/applications/belgegoz.desktop https://raw.githubusercontent.com/dinler03/belgegoz/main/assets/icon/belgegoz.desktop
```

## Kullanım

### Arayüz

1. **Klasör aç** ile belgelerinizin bulunduğu klasörü seçin (veya **Dosya aç**; Windows'ta ve Linux'un X11
   oturumunda sürükle-bırak da çalışır, Wayland oturumunda çalışmaz).
   Listede belge varsa program bunların kalıp kalmayacağını sorar.
2. Soldaki listeden belgeyi seçin. − / + / Sığdır veya Ctrl + fare tekerleği ile yakınlaştırın.
3. **PDF kaydet** (seçili belge), **Tümünü PDF kaydet** (liste süzülmüşse **Görünenleri PDF kaydet**) veya **Yazdır**
   (PDF'i varsayılan görüntüleyicide açar). Toplu kayıtta belgeleri listedeki sırayla **tek PDF** yapabilir ya da her
   birini ayrı kaydedebilirsiniz.

Komut satırından dosya ya da klasör de verilebilir: `belgegoz faturalar/`

### Komut satırı

```bash
belgegoz-cli fatura.xml                  # fatura.pdf (XML'in yanına)
belgegoz-cli fatura.xml -o cikti.pdf     # çıktı yolunu belirt
belgegoz-cli klasor/ -o pdfler/          # klasördeki tüm .xml dosyaları (alt klasörler hariç)
belgegoz-cli fatura.xml --open           # oluştur ve görüntüleyicide aç
belgegoz-cli --help                      # tüm seçenekler
```

Windows'ta bir XML dosyasını `belgegoz-cli.exe` üzerine sürükleyip bırakmak yeterlidir.

Aynı adlı bir PDF zaten varsa üzerine yazılmaz; yenisi `fatura (2).pdf` adıyla kaydedilir. Yalnızca `-o` ile
adını verdiğiniz PDF dosyasının üzerine yazılır. Birden çok belge dönüştürülürken `-o` klasör adı sayılır ve her
belge ayrı PDF olur; tek PDF'te birleştirme yalnızca arayüzdedir.

## GİB görünüm düzeni

Belgeler, GİB'in örnek görünüm şablonlarındaki yerleşime göre uygulamanın kendi çizim motoruyla üretilir
(XSLT çalıştırılmaz). Karekod, GİB Karekod Standardı Kılavuzu (Şubat 2023, sürüm 1.0) alan adlarıyla JSON
olarak üretilir.

> **Uyarı:** Bu program resmi bir GİB uygulaması değildir. Hukuken geçerli belge, imzalı XML dosyasının
> kendisidir; bu programın çıktısı yalnızca görüntüleme içindir.

## Gizlilik

Program hiçbir veriyi internete göndermez. **Yazdır** düğmesi, belgenin bir PDF kopyasını sistemin geçici
klasöründe yalnız size açık bir alt klasöre (`belgegoz-yazdir-*`) yazar; program kapanınca bu klasör silinir.
Silinemeyen kopyalar (ör. görüntüleyici dosyayı açık tutuyorsa) bir günden eskiyse sonraki açılışta temizlenir.

## Bilinen sınırlamalar

- XML içine gömülü XSLT şablonu çalıştırılmaz; şirket logosu, kaşe ve imza görselleri gösterilmez.
- e-Müstahsil ve e-SMM resmi örneklerle denenmedi. Bu iki belgede GİB logosu çizilmez; karekoddaki kesinti
  tutarları vergi kodu veya adından belirlenir. Resmi kullanımdan önce kontrol edin.
- Elektronik imza doğrulanmaz.
- Not alanına `data:...;base64,` olarak gömülen görseller (kaşe, imza, logo) gösterilmez.
- Uygulama yanıtı ve irsaliye yanıtı XML'leri görüntülenmez. Arayüz klasör taramasında bunları atlar;
  `belgegoz-cli` her biri için hata yazar, diğer dosyaları dönüştürür ve 1 çıkış koduyla biter.
- **Yazdır** doğrudan yazıcıya göndermez; açılan PDF görüntüleyiciden yazdırılır.
- 50 MB'tan büyük XML dosyaları açılmaz.
- Boru dosyaları (dosya gibi görünen, programlar arasında veri aktaran kanallar) ve aygıt dosyaları (donanımı
  ya da sistem kaynağını dosya gibi gösteren özel dosyalar) açılmaz; yalnızca normal dosyalar okunur.
- Yalnızca UBL 2 ad alanındaki (`urn:oasis:names:specification:ubl:schema:xsd:...`) belgeler okunur.

## Kaynaktan derleme

Güncel kararlı Rust gerekir ([rustup](https://rustup.rs)). Linux'ta ayrıca C derleyicisi ve bağlayıcısı gerekir;
Debian/Ubuntu için: `sudo apt install build-essential pkg-config`.

```bash
cargo build --release                  # yalnızca belgegoz-cli
cargo build --release --features gui   # + belgegoz
cargo test
```

Çıktılar `target/release/` altında oluşur.

Linux'tan Windows için çapraz derleme (Debian/Ubuntu). Bağlayıcı **binutils 2.44 veya daha yeni** olmalıdır
(Debian 13, Ubuntu 25.04 ve sonrası); eskisiyle derlenen program hatasız derlenir ama Windows'ta açılışta çöker:

```bash
rustup target add x86_64-pc-windows-gnu
```

```bash
sudo apt install gcc-mingw-w64-x86-64
```

```bash
cargo build --release --target x86_64-pc-windows-gnu --features gui
```

`windows-gnu` hedefinde uygulama ikonu `.exe` dosyalarına gömülür (MSVC derlemesinde eklenmez).

## Proje yapısı

```
src/lib.rs                     çekirdek kütüphane
src/parser.rs, src/model.rs    UBL-TR ayrıştırma ve veri modeli
src/pdf.rs                     sayfa yerleşimi ve PDF yazımı
src/gib.rs                     karekod içeriği ve GİB logoları
src/fmt.rs, src/convert.rs     Türkçe biçimlendirme, dönüşüm yardımcıları
src/desktop.rs                 PDF açma, dosya adları, geçici yazdırma klasörü
src/list.rs                    liste sıralama, dönem ve alt toplamlar
src/main.rs                    komut satırı aracı
src/bin/belgegoz.rs            arayüz
build.rs                       Windows .exe ikonu
samples/                       kurgusal örnek belgeler
assets/                        yazı tipleri, logolar ve uygulama ikonu
tests/cli.rs                   komut satırı aracının testleri
docs/                          ekran resimleri ve indirme düğmeleri
tools/                         lisans üreteçleri, paketleme ve .exe denetimi
```

## Katkıda bulunma

[CONTRIBUTING.md](CONTRIBUTING.md) dosyasına bakın. Hata bildirirken **gerçek fatura veya kişisel veri
paylaşmayın**. Güvenlik açıkları için: [SECURITY.md](SECURITY.md). Sürüm notları: [CHANGELOG.md](CHANGELOG.md).

## Lisans

Copyright (C) 2026 dinler03

Bu program özgür yazılımdır: Free Software Foundation tarafından yayımlanan GNU Genel Kamu Lisansı'nın
3. sürümü veya (tercihinize göre) daha sonraki herhangi bir sürümü (GPL-3.0-or-later) koşulları altında
yeniden dağıtabilir ve/veya değiştirebilirsiniz.

Program, faydalı olacağı umuduyla dağıtılmaktadır ancak HİÇBİR GARANTİSİ YOKTUR; SATILABİLİRLİK veya BELİRLİ
BİR AMACA UYGUNLUK zımni garantisi dahi verilmez. Ayrıntılar için: [LICENSE](LICENSE).

Lisans kapsamı dışındakiler:

- Gömülü Liberation Sans yazı tipi SIL Open Font License altındadır
  ([assets/LICENSE-Liberation.txt](assets/LICENSE-Liberation.txt)).
- GİB logoları (`assets/gib-*.jpg`, ekran resimlerinde de görünür) Gelir İdaresi Başkanlığı'na aittir.

Üçüncü taraf paketlerin telif ve lisans metinleri [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)
dosyasındadır. İndirme paketlerindeki `LISANSLAR.txt`, o programın içerdiği bileşenlerin lisans metinlerini
taşır; derlenmiş programları dağıtırken onu birlikte verin.
