# Shanami Task Manager

Shanami adı, Shakugan no Shana’daki Shana ile Mami Kawada’nın adlarından türetildi.

## Amaç

Windows 11’de yerleşik Görev Yöneticisi’nin sekiz sayfasını koruyan, hızlı açılan ve kullanıcı girdisine hızlı yanıt veren bir uygulama geliştir. Performansı yalnızca Shanami’nin kendi hedeflerine göre değerlendir. Veri doğruluğunu ayrıca sınayıp raporla.

## Ürün kararları

- Yalnızca Windows 11 x64 hedeflenir. ARM64 ve x86 için paket üretilmez.
- Tamamen native Rust kullan. WebView, HTML, CSS ve JavaScript kullanma. Kurulum gerektirmeyen tek bir portable `.exe` dağıt.
- Sistem verilerini hazır Rust kütüphaneleriyle topla. Kütüphane seçiminde sayaç kapsamını, doğruluğu ve örnekleme maliyetini ölç.
- Kullanıcı ayarlarını Windows AppData klasöründe sakla.
- Uygulamayı standart kullanıcı yetkileriyle başlat. Yalnızca seçilen işlem gerektiriyorsa yönetici yetkisi iste.
- Pencere yeniden açıldığında son konumunu, boyutunu ve açık sayfayı geri yükle.
- Çok kısa, akıcı ve hafif animasyonlar kullan. Animasyon sırasında kullanıcı girdisini bekletme.
- Projeyi GPLv3 lisansıyla açık kaynak olarak yayımla.
- Windows 11 Görev Yöneticisi’nin klavye kısayollarını aynı işlevlerle destekle.
- Uygulama simgesinde kızıl alev ile performans grafiğini birleştir.
- Windows 11 Fluent Design çizgisinde kompakt bir arayüz oluştur. Shanami kimliği için küçük kızıl vurgular kullan. Sistem temasındaki değişiklikleri izle. Sistem diline göre Türkçe veya İngilizce seç.
- Tek uygulama örneği çalıştır. Pencere kapandığında uygulama tepsi simgesi olmadan hazır beklesin. Yeniden çağrıldığında mevcut pencereyi öne getir. Ayarlardan tamamen çıkış sun.
- Arayüzü etkin monitörün yenileme hızına uydur. Veri toplama sıklığını çizim hızından bağımsız yönet. Görünürken 100–1000 ms arasında ayarlanabilir örnekleme sun.
- Yalnızca görünür sayfanın ihtiyaç duyduğu sistem verilerini topla. Sayfa değişince artık gerekmeyen sayaçları durdur. Pencere gizliyken sistem verisi örneklemeyi ve çizimi durdur.
- Telemetri ve analitik kullanma. Uygulamanın internet erişimini GitHub Releases üzerinden sürüm kontrolüyle sınırla. Yeni sürüm bulunduğunda projenin ilgili GitHub Releases sayfasını varsayılan tarayıcıda aç. Uygulama paketi kendisi indirmesin.

## Sayfalar ve kabul ölçütleri

| Sayfa | Doğrulanacak davranış |
| --- | --- |
| İşlemler | Uygulamaları, arka plan ve Windows işlemlerini grupla. Sütun seçimini ve sıralamayı koru. Windows 11 Görev Yöneticisi’ndeki gibi kaynak kullanımı arttıkça hücre rengini yoğunlaştır. |
| Performans | CPU, bellek, disk, ağ ve mevcut GPU verilerini GPU hızlandırmalı grafiklerle göster. |
| Uygulama geçmişi | Sayfa açıldığında Windows’ta mevcut geçmiş verilerini oku. Uygulama bazında birikmiş kaynak kullanımını ve ölçüm dönemini göster. Eksik veriyi sıfır olarak gösterme. |
| Başlangıç uygulamaları | Başlangıç durumunu göster. Desteklenen kayıtları etkinleştirip devre dışı bırak. |
| Kullanıcılar | Oturumları ve kullanıcı başına kaynak tüketimini göster. |
| Ayrıntılar | İşlemleri PID bazında listele. Sütun seçimi, sıralama ve filtreleme sun. |
| Hizmetler | Hizmet durumlarını göster. Yetki varsa başlatma, durdurma ve yeniden başlatma sun. |
| Ayarlar | Yenileme, sonlandırma onayı, Windows entegrasyonları, güncelleme ve tamamen çıkış seçeneklerini sun. |

Ek sayfa açma. İşlem yönetimini sonlandırma, desteklenen işlemleri yeniden başlatma, dosya konumunu açma ve özelliklerle sınırla.

### Arama ve işlem güvenliği

- Ad, PID, yayıncı ve dosya yolu üzerinden yazarken ara. `cpu>10` ve `ram>500mb` filtrelerini destekle. Geçersiz filtreyi kullanıcıya bildir.
- Her veri yenilemesinde işlem listesini seçili sütuna ve yöne göre yeniden sırala. Fare listenin üzerindeyken de sıralamayı sürdür.
- Liste yenilenirken seçimi aynı işlem örneğinde tut. Sonlandırmadan önce işlem kimliğini tekrar doğrula. Yeniden kullanılmış PID başka işlemi hedeflememeli.
- Normal işlemler için onay tercihi sun. Kritik sistem işlemlerinin koruması bu tercihten bağımsız kalsın. Erişim reddini açıkça göster.

## Performans bütçesi

Bunlar ölçülmemiş hedefler. Test bilgisayarını, Windows sürümünü, ekran hızını, işlem sayısını ve örnekleme aralığını sonuçlarla kaydet.

| Ölçüm | Hedef |
| --- | --- |
| Sıcak açılış, hazır süreçten etkileşimli listeye | <100 ms |
| Soğuk açılış, süreç yokken başlatmadan etkileşimli listeye | <300 ms |
| RAM, özel çalışma kümesi | <30 MB |
| Boşta CPU, toplam sistem kapasitesine göre | <%0,1 |
| Arayüz | Uyumlu ekranda 144 FPS ve üzeri |
| Liste kapasitesi | En az 10.000 işlem |
| Dağıtılan tek çalıştırılabilir dosya | <10 MB |

Sürüm derlemesinde açılışları tekrarla. Medyan ve 95. yüzdelik değerlerini raporla. Görünür boşta, gizli bekleme ve 100 ms örnekleme sonuçlarını ayır. Kaydırma, arama ve sıralamada girdi gecikmesini ve kaçırılan kareleri ölç. 10.000 satırlık sentetik testi gerçek işlem ölçümlerinden ayrı raporla.

### Referans donanım profilleri

Düşük, orta ve üst seviye Windows 11 x64 sistemlerde aynı sürüm derlemesini ve aynı test senaryolarını çalıştır. Her profil için işlemci ve GPU modeli, RAM kapasitesi, depolama türü, ekran çözünürlüğü ve yenileme hızını kaydet.

Her profili aynı performans bütçesine göre ayrı değerlendir. Üç profilin ortalaması tek bir profildeki başarısızlığı telafi etmez. 144 FPS hedefini yalnızca 144 Hz veya üzerini destekleyen ekranlarda değerlendir. Daha düşük hızlarda etkin monitörün yenileme hızına uyumu doğrula. Hiçbir ekran 144 Hz desteklemiyorsa 144 FPS hedefi ölçülmemiş kalır.

### Ölçüm ve optimizasyon döngüsü

Hedeflerden biri kaçarsa ilgili aşamayı tamamlanmış sayma. Darboğazı profille, tek değişikliğin etkisini aynı koşullarda ölç ve önceki sonuçla karşılaştır. Hedefler sağlanana kadar optimizasyona devam et. Eşikleri gevşetme veya özellik çıkarma. Henüz ölçülemeyen hedefleri raporda açık bırak.

| Senaryo | Yöntem | Kontrol |
| --- | --- | --- |
| Açılış | Aynı veri yüküyle sıcak ve soğuk başlatmaları ayrı tekrarla. İşlemler sayfasında ilk gerçek satırların çizildiği ve girdinin kabul edildiği anı kaydet. | Boş pencereyi hazır sayma. Diğer sayfalara geri dönüşü ayrıca ölç. |
| Boşta bekleme | Görünür ve gizli durumda eşit sürelerle CPU ve özel çalışma kümesini kaydet. Gizleme ve geri açma döngülerini tekrarla. | Gizliyken yeni sistem örneği ve çizim sayısı sıfır olmalı. Bellekte sürekli artış olup olmadığını incele. |
| Yoğun liste | 10.000 kayıtta değerleri değiştir, satır ekle ve kaldır. 100 ms ve 1000 ms aralıklarında ara, kaydır ve sırala. | Güncellemeler birikmemeli. Seçim farklı bir işleme geçmemeli. |
| Kare süresi | Uyumlu ekranlarda kesintisiz kaydırma ve grafik çizimi sırasında sunulan karelerin sürelerini kaydet. | 144 Hz için kare başına yaklaşık 6,94 ms bütçeyi ve kaçırılan kareleri raporla. Durağan ekranda sürekli çizim gerektirme. |
| Paket | Dağıtılacak x64 sürüm dosyasının bayt sayısını kaydet. Temiz Windows 11 ortamında çalıştır. | Tek dosya hedefini ve dosya boyutunu son paket üzerinde doğrula. |

Her çalışmada sürüm kimliği, donanım profili, test koşulları, ham ölçümler, hedef, sapma ve sonuç yer alsın. Ölçüm verilerini yerel tut. Üç profilin kesin donanım bileşenleri, tekrar sayısı, ölçüm süresi ve eşiklerin hangi istatistiğe uygulanacağı ilk ölçümden önce kesinleştirilecek.

## Önerilen modül yapısı

Aşağıdaki yollar geliştirme taslağıdır. Kütüphane seçimi ve modül sınırları uygulamaya geçmeden önce netleştirilecek.

| Yol | Sorumluluk | Bağımlılık |
| --- | --- | --- |
| `src/model/` | İşlem kimliği, zaman damgası, sayaç birimleri ve kullanılamayan değerleri tanımla. | Arayüzden ve veri sağlayıcısından bağımsız |
| `src/collect/` | Rust kütüphanelerinden istenen sayaçları oku ve ortak veri modeline dönüştür. | `model`, seçilecek veri kütüphaneleri |
| `src/sampling/` | Görünür sayfa, sütunlar, filtreler ve yenileme aralığına göre örneklemeyi yönet. | `collect`, `model` |
| `src/processes/` | Gruplama, filtreleme, sıralama ve seçim takibini yürüt. | `model` |
| `src/windows/` | İşlem ve hizmet eylemlerini, oturum açılışını ve varsayılan uygulama entegrasyonunu yönet. | `model`, Windows entegrasyonları |
| `src/settings/` | AppData içindeki tercihleri yükle, doğrula ve kaydet. | Kullanıcı profili |
| `src/updates/` | GitHub Releases sürüm bilgisini karşılaştır ve tarayıcıda ilgili sayfayı aç. | Proje deposu ve sürüm bilgisi |
| `src/ui/` | Sekiz sayfayı, grafik çizimini, tema ve dil değişimlerini yönet. | `model`, `processes`, seçilen arayüz |
| `src/main.rs` | Tek örneği, pencere yaşam döngüsünü ve modüller arasındaki iletişimi yönet. | Uygulama modülleri |
| `tests/`, `benches/` | İşlev testlerini, sentetik verileri ve tekrarlanabilir ölçümleri tut. | Test edilen modüller |

### Veri akışı

1. Görünür sayfa ihtiyaç duyduğu alanları bildirir. Gizli sütundaki bir filtre de o alanı gerekli kılar.
2. Örnekleyici yalnızca gerekli alanları toplar. Yavaş veri okuma, kullanıcı girdisini veya çizimi bekletmez.
3. Liste ve grafikler aynı örnek içindeki zaman damgalı değerleri kullanır. Önceki sayfadan geç gelen sonuç yeni sayfaya uygulanmaz.
4. Her yenilemede filtre ve sıralama yeniden uygulanır. Seçim satır numarası yerine işlem örneğiyle izlenir.
5. Gizleme örneklemeyi durdurur. Geri açılışta yeni örnek istenir. Tam çıkışta bekleyen işler sonlandırılır.

## Geliştirme sırası

1. **Performans altyapısı.** Arayüzden önce veri toplama, dinamik örnekleme ve sıralamayı kur. Gerçek işlemlerle ve 10.000 satırlık sentetik veriyle örnekleme süresini, CPU ve RAM tüketimini ölç. Sayaçları aynı zaman aralığında Windows verileriyle karşılaştır.
2. **Arayüz seçimi.** Win32 + Direct2D/DirectWrite, egui ve Slint prototiplerinde aynı işlem listesini ve grafiği kullan. Açılış süresi, RAM, CPU, girdi gecikmesi ve kaçırılan kareleri karşılaştır. Arayüz teknolojisini sonuçlara göre seç. Windows entegrasyonlarını ayrı ayrı dene.
3. **İşlemler.** Listeyi, aramayı ve temel işlem eylemlerini tamamla. Veri toplama sırasında pencerenin yanıt vermeye devam ettiğini doğrula.
4. **Performans sayfası.** Grafikleri ekle. Monitör değişimini, hızlı kaydırmayı, gizleme ve geri açmayı test et.
5. **Kapsam.** Ortak listeyi kullanan Ayrıntılar sayfası dahil kalan altı sayfayı tamamla. İki dilde, açık ve koyu sistem temalarında, farklı ekran ölçeklerinde doğrula.
6. **Dağıtım.** Otomatik başlangıcı, varsayılan yapma ve geri almayı, her zaman üstte tutmayı ve indirme sayfasının tarayıcıda açıldığını doğrula. Temiz Windows 11 ortamında tek dosyayı çalıştır. Performans bütçesini yeniden ölç.

### Görevler ve kabul testleri

| Görev | Önkoşul | Yapılacak iş ve geçme koşulu |
| --- | --- | --- |
| T01 | Ölçüm koşulları | x64 ölçüm düzenini kur. Aynı sentetik girdiyle tekrarlanan testlerde satır sayısı, sıralama ve beklenen filtre sonuçları eşleşsin. |
| T02 | T01 | Veri kütüphanelerini sayaç kapsamı, doğruluk, maliyet ve GPLv3 uyumu açısından değerlendir. Desteklenmeyen alanları ve yetki gereksinimlerini kaydet. |
| T03 | T02 | Dinamik örneklemeyi kur. Sahte veri sağlayıcısıyla sayfa değişimi, yavaş yanıt ve gizleme sırasında hangi sayaçların okunduğunu doğrula. |
| T04 | T03 | Üç arayüz prototipini aynı veriyle ölç. Sonuçları ve seçim gerekçesini kaydet. Hedefi kaçıran ölçümler için optimizasyon döngüsünü uygula. |
| T05 | T04 | İşlemler ve Ayrıntılar için ortak listeyi kur. Metin, PID, iki sayısal filtre, geçersiz ifade ve sürekli sıralama testlerini geçir. |
| T06 | T05, koruma kararı | Deneme işlemi üzerinde onay, iptal, erişim reddi ve işlem kapanması durumlarını sına. Kritik işlem ve PID tekrar kullanımını sahte verilerle test et. Yanlış hedefte eylem çalışmasın. |
| T07 | T04 | Performans grafiklerini kur. GPU verisi yokken diğer grafikler çalışsın. Monitör değişince çizim hızı uyarlansın. |
| T08 | T05, T07 | Ayrıntılar, geçmiş, başlangıç, kullanıcılar, hizmetler ve ayarlar sayfalarını tamamla. Her sayfayı yukarıdaki kabul tablosuna göre doğrula. Ayarları tam çıkıştan sonra tekrar yükle. |
| T09 | T06, T08 | Tek örnek, kısayollar ve Windows entegrasyonlarını sınama ortamında doğrula. İkinci başlatma açık veya gizli pencereyi öne getirsin. Tam çıkıştan sonra süreç kalmasın. |
| T10 | T09, depo adresi | Güncel, eski, yeni, bozuk ve çevrimdışı sürüm yanıtlarını sına. Yalnızca daha yeni sürümde doğru GitHub Releases sayfası açılsın. Paket indirilmesin. |
| T11 | T01–T10 | Sekiz sayfayı Türkçe ve İngilizce, açık ve koyu tema ile doğrula. Son x64 pakette performans ölçümlerini üç donanım profilinde tekrarla. Başarısız veya ölçülmemiş hedef varken sürümü hazır sayma. |

### Riskler ve doğrulama

| Risk | Doğrulama ve önlem |
| --- | --- |
| Hızlı örnekleme CPU bütçesini aşar | Veri toplama, sıralama ve çizim sürelerini ayrı ölç. Gereksiz alan okumalarını ve tekrarlanan hesapları kaldır. |
| Arayüz kütüphanesi boyut veya RAM hedefini aşar | Aynı içerikli sürüm derlemelerini ölç. Bağımlılıkların katkısını incele ve optimizasyon sonrası işlev testlerini tekrarla. |
| Windows geçmiş verisi eksik kalır | Desteklenen veri kaynaklarını T02’de doğrula. Ölçüm dönemini belirt. Eksik veriyi gizli örneklemeyle tamamlama. |
| Sürekli sıralama sırasında hedef değişir | Eylem öncesi kimliği tekrar doğrula. Kimlik doğrulanamazsa işlemi iptal et. |
| Güncelleme kaynağına erişilemez | Çevrimdışı açılışı ve zaman aşımını test et. Sürüm kontrolü ana pencerenin açılmasını bekletmesin. |

## Windows entegrasyonu ve açık kararlar

- Varsayılan görev yöneticisi olma seçeneğini kullanıcı etkinleştirsin. Ctrl + Shift + Esc ve görev çubuğu sağ tık menüsünü ayrı ayrı test et. İki girişin de aynı pencereyi açtığını doğrula.
- Tek tıkla önceki duruma dönmeyi test et. Portable dosya taşındığında veya silindiğinde Windows Görev Yöneticisi’ne erişimin nasıl korunacağını çözmeden varsayılan yapma özelliğini yayımlama.
- Windows oturum açılışında otomatik çalışmayı ve her zaman üstte tutmayı ayrı seçenekler olarak doğrula.
- Sistem verilerini toplayacak Rust kütüphaneleri, hangi işlemlerin yönetici yetkisi gerektirdiği ve kritik işlem koruması henüz belirlenmedi.
- GitHub depo adresi, sürüm kontrolünün ne zaman yapılacağı ve sürüm bilgisinin doğrulama yöntemi açık.
