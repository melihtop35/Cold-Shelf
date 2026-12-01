ColdShelf — Güncelleme Sistemi & Kod Denetimi TODO Listesi

Bu liste, Cold-Shelf deposunun (v0.2.0) güncelleme akışı, paketleme ve genel yapı denetiminde tespit edilen iyileştirme maddelerini içerir.

1. Kritik — Linux .deb (GitHub Pages APT Deposu) ve Kararlı Sürüm Akışı

[ ] Kararlı sürüm workflow'una .deb paket üretimi ve GitHub Pages Statik APT Deposu ekle (.github/workflows/release-stable.yml)

Mevcut durum: ci.yml (Beta) hem .deb hem .AppImage üretirken, release-stable.yml Linux matrisinde yalnızca bundles: appimage üretiyor.

Yapılacak:

Linux matrisini bundles: "deb,appimage" yap; latest.json yine imzalı .AppImage + .sig girdisini kullansın (Tauri v2 Updater), oluşan .deb dosyası da GitHub Release varlıklarına + SHA256SUMS.txt listesine eklensin.

GitHub Actions Secrets'a bir GPG imzalama anahtarı (APT_GPG_PRIVATE_KEY / APT_GPG_PASSPHRASE) ekleyip release-stable.yml içinde dpkg-scanpackages + apt-ftparchive ile GPG imzalı APT deposu (Packages.gz, Release, InRelease, coldshelf.gpg) üret ve ücretsiz GitHub Pages (gh-pages branch'i) üzerinden yayınla.

.deb paketine bir postinst (kurulum sonrası) betiği ekle (tauri.conf.json -> bundle.linux.deb.files / postInstallScript): ilk .deb kurulumunda /usr/share/keyrings/coldshelf.gpg ve /etc/apt/sources.list.d/coldshelf.sources dosyalarını otomatik oluştursun (VS Code / Chrome yöntemi).

Paket arama adımında ci.yml ile tutarlı olması için find target/release/bundle src-tauri/target/release/bundle ... yollarını birlikte kontrol et.

Kod ilerlemesi:

[x] Kararlı workflow'da Linux .deb + AppImage üretimi, GitHub Release varlığı ve SHA256SUMS.txt desteği eklendi.
[x] imzalı Packages.gz/Release/InRelease ve coldshelf.gpg üreten gh-pages yayın adımı eklendi.
[x] Debian paketine postinst betiği ve paketlenmiş APT public key yapılandırması eklendi.
[x] Paket arama adımı iki target/release/bundle yolunu da kontrol ediyor.
[ ] GitHub Actions secret'larını ekle, Pages kaynağını gh-pages olarak yapılandır ve canlı yayını doğrula.

[x] .deb kurulumlarında açılışta otomatik kontrol + kullanıcı onaylı tek tık APT güncellemesi ekle (src-tauri/src/lib.rs, src/components/UpdateNotice.tsx)

Mevcut durum: update_installation_kind() Linux .deb kurulumunda "unsupported" dönüyor ve UpdateNotice.tsx erken çıkış yaptığı için .deb kullanıcıları yeni sürümü hiç görmüyor.

Yapılacak:

update_installation_kind() Linux'ta APPIMAGE yoksa ve sistemde dpkg -s coldshelf (veya /etc/apt/sources.list.d/coldshelf.sources) mevcutsa "deb" döndürsün.

UpdateNotice.tsx uygulama her açıldığında Windows, AppImage ve .deb için yeni sürüm kontrolü yapsın (latest.json sürümü mevcut sürümden büyükse bildirim göstersin).

Kullanıcı "Güncellemeyi indir ve kur" dediğinde:

Windows / Linux AppImage: Mevcut tauri-plugin-updater (update.downloadAndInstall()) ile tam otomatik kurup yeniden başlatsın.

Linux .deb: Rust tarafında sabit, güvenli bir install_deb_apt_update komutu üzerinden pkexec sh -c "apt-get update && apt-get install --only-upgrade -y coldshelf" çağırıp grafik şifre onayıyla GPG imzalı APT deposundan güncellesin ve ardından uygulamayı yeniden başlatsın.

2. Orta — Güncelleme Kullanıcı Deneyimi (UX)

[ ] Açılışta sessiz güncelleme kontrolünde ağ/404 hatalarını UI'a basma (src/components/UpdateNotice.tsx)

Mevcut durum: Kullanıcı çevrimdışıyken veya henüz ilk kararlı (non-prerelease) sürüm yayınlanmamışken latest.json 404 döndüğünde catch bloğu üstte sarı/uyarı hata bandı gösteriyor.

Yapılacak: Uygulama açılışındaki arka plan kontrolünde ağ/404 hatalarını yalnızca konsola veya diagnostics loguna yaz; hata mesajını sadece kullanıcı elle "Güncellemeleri kontrol et" butonuna bastığında veya indirme/kurulum sırasında göster.

[ ] Ayarlar ekranında platforma göre metin göster ve manuel kontrol butonu ekle (src/components/settings/GeneralSettings.tsx)

Mevcut durum: Satır 238'deki updates.unsupported açıklaması platform kontrolü olmadan Windows ve AppImage kullanıcılarına da sürekli gösteriliyor; manuel güncelleme kontrol butonu yok.

Yapılacak: update_installation_kind sonucuna göre updates.unsupported metnini yalnızca gerçekten desteklenmeyen kurulumlarda göster; Windows, AppImage ve .deb kurulumlarında manuel "Güncellemeleri kontrol et" butonu ekle.

[ ] Güncelleme kurulduktan sonra tek tıkla / otomatik yeniden başlatma ekle (src/components/UpdateNotice.tsx, src-tauri/Cargo.toml, src-tauri/capabilities/default.json)

Mevcut durum: update.downloadAndInstall() sonrasında (özellikle Linux AppImage'da) yalnızca "ColdShelf'i yeniden başlatın" metni gösteriliyor.

Yapılacak: @tauri-apps/plugin-process (relaunch()) ekleyerek kurulum tamamlandığında otomatik yeniden başlatma veya "Şimdi yeniden başlat" butonu sun.

3. Güvenlik & Sürüm Yayınlama Hazırlığı

[ ] Üretim için Content Security Policy (CSP) tanımla (src-tauri/tauri.conf.json)

Mevcut durum: app.security.csp değeri null (devre dışı).

Yapılacak: Yerel uygulama varlıklarına, asset: protokolüne ve gerekli harici medya kaynaklarına izin veren sıkılaştırılmış bir CSP tanımla.

[ ] GitHub Secrets ve imzalama anahtarlarını ilk kararlı sürüm öncesi doğrula (.github/workflows/release-stable.yml, src-tauri/tauri.conf.json)

TAURI_SIGNING_PRIVATE_KEY (ve kullanılıyorsa TAURI_SIGNING_PRIVATE_KEY_PASSWORD) ile APT için APT_GPG_PRIVATE_KEY GitHub Actions Secrets altında tanımlı olmalı ve tauri.conf.json içindeki pubkey ile eşleşmeli.

requireSignedVersion: true ayarı aktif olduğundan (Tauri CLI Release Notes), v0.2.0 kararlı etiketi yayınlandığında latest.json sürümünün .sig içindeki imzalı sürümle eşleştiğini doğrula.

Doğrulanan & Tamamlanan Kısımlar

[x] RealJewel 180° STL'leri ve 3B önizleme uyumu: case_geometry.rs (hinge_origin_mm: [2.6, 0.0, total_depth - 2.2], total_depth_mm, göbeksiz STL yükleme), physicalModels3d.ts (ön/arka kapak hizalaması) ve BoxArt3DViewer.tsx (180° açılma kaydırıcısı) tutarlı şekilde güncellenmiş.

[x] Sürüm tutarlılığı: package.json, package-lock.json, Cargo.toml ve src-tauri/tauri.conf.json dosyalarının tamamı 0.2.0 olarak eşleşiyor.
