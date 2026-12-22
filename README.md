# UMTClicker

Windows için hafif, açık kaynak bir otomatik tıklayıcı. Arayüz Rust (Win32 + Direct2D), tıklama motoru C++.
WebView ve arayüz kütüphanesi yoktur.

*A small open-source auto clicker for Windows: Rust (Win32 + Direct2D) UI, C++ click engine. [English below](#english).*

**[⬇ Son sürümü indir / Download the latest release](https://github.com/umutlab/UMTClicker/releases/latest)**
— kurulum (`setup.exe`) ya da kurulumsuz (`portable.zip`), Windows 10/11 64 bit.

<p align="center">
  <img src="docs/images/main-dark.png" width="740" alt="UMTClicker ana penceresi, koyu tema: hız, kısayol, fare tuşu ve görev döngüsü ayarları">
</p>

<p align="center">
  <img src="docs/images/main-light.png" width="740" alt="UMTClicker ana penceresi, açık tema">
</p>

<p align="center">
  <img src="docs/images/settings-general.png" width="370" alt="Genel ayarlar: dil seçimi ve kullanım istatistikleri">
  <img src="docs/images/settings-look.png" width="370" alt="Görünüm ayarları: tema, vurgu rengi ve kar efekti">
</p>

## Özellikler

- 0,1 – 300 CPS arasında istediğiniz hız (`18,9` ya da `18.9`), saniye ya da dakika başına
- Görev döngüsü: tuşun her tıklamada ne kadar basılı kalacağı (%1–90)
- Aç/kapa (kısayol, varsayılan **F6**) ya da basılı tut (varsayılan **yan fare tuşu 1**)
- Sol, sağ veya orta tuş; imleç konumuna ya da sabit bir noktaya
- Çerçevesiz, koyu ya da açık tema, vurgu rengi seçimi, kar efekti, üstte tutma
- Başlama/durma sesleri ve ekran köşesinde çalışma göstergesi
- Kullanım istatistikleri (7/30/90 gün); yalnızca bilgisayarınızda tutulur
- Yeni sürüm çıkınca haber verir ve nelerin değiştiğini gösterir
- Türkçe ve İngilizce arayüz, klavyeyle tam kullanım
- Boştayken %0 CPU (kar kapalıyken ya da pencere odakta değilken)

Program aynı anda iki kez açılabilir (örneğin biri sol, biri sağ tuş için). İkinci kopya **UMTClicker 2**
adıyla, kendi ayarlarıyla ve **F7** kısayoluyla (basılı tut: yan fare tuşu 2) gelir. 300 CPS sınırı her
kopya için ayrıdır. İki kopya aynı anda tıklarken fareyi sırayla kullanır; bu yüzden hızları biraz
düşebilir ve uzun basış süresi kısalır. DLL'ler yalnızca System32'den yüklenir.

Program kendi penceresine tıklamaz. Rastgele aralık üretmez ve hile korumasını aşmaya çalışmaz.
Birçok çevrim içi oyun otomatik tıklamayı yasaklar; kullanmadan önce oyunun kurallarına bakın.

## Kullanım

- **Portable:** `UMTClicker.exe` dosyasını yazılabilir bir klasörden çalıştırın; ayarlar yanındaki
  `UMTClicker.ini`, istatistikler `UMTClicker-stats.txt` dosyasına kaydedilir.
- **Kurulum:** ayarlar `%APPDATA%\UMTClicker` altında tutulur. Kurulum sihirbazı masaüstü kısayolu, başlat/durdur sesi, kar efekti ve köşe simgesi için sorar; bu seçimler sonradan programdan da değiştirilebilir.
- Yönetici olarak çalışan oyunlar için programı da yönetici olarak açın. Bunun için kurulumda "tüm kullanıcılar"
  seçeneğini kullanın: Program Files'taki dosya, yönetici izni olmadan değiştirilemez.
- Exe imzasız olduğundan Windows SmartScreen uyarı gösterebilir.

## Güncelleme bildirimi

Program açılışta, günde en fazla bir kez, `github.com/umutlab/UMTClicker` deposunun son sürümünü sorar. Yeni sürüm varsa ana pencerede bildirim çıkar; **Güncelleme** sayfasında nelerin değiştiği görünür. **İndir** yalnızca sürüm sayfasını tarayıcıda açar; program kendiliğinden bir şey indirmez ve kurmaz. Kişisel veri gönderilmez (GitHub her web isteğinde olduğu gibi IP adresini görür). Güncelleme sayfasından ya da kurulum sırasında kapatılabilir.

### Yeni sürüm yayımlamak

1. `crates/app/Cargo.toml`, `crates/core/Cargo.toml` ve `crates/engine/Cargo.toml` içindeki `version` değerini artırın (ör. `0.3.0`).
2. `cargo test --workspace` çalıştırın (`Cargo.lock` yeni sürüme güncellenir), ardından `scripts\package.ps1` ile paketleri üretin.
3. GitHub'da `v0.3.0` etiketiyle (**v + üç sayı**) bir sürüm yayımlayın, `dist` içindeki zip ve setup dosyalarını ekleyin.
4. Sürüm açıklamasına değişiklikleri kısa maddeler halinde yazın; kullanıcılar bunun ilk 12 satırını görür.

Taslak ve ön sürümler bildirilmez. Depo herkese açık olmalıdır.

## Derleme

Gerekenler: Rust (MSVC), Visual Studio 2022 Build Tools (C++). Kurulum paketi için ayrıca Inno Setup 6 ya da 7.

```powershell
cargo test --workspace
```

```powershell
powershell -ExecutionPolicy Bypass -File scripts\package.ps1
```

Çıktılar `dist\` klasörüne yazılır.

| Klasör | İçerik |
|--------|--------|
| `crates/engine` | C++ tıklama motoru ve Rust sarmalayıcısı |
| `crates/app` | Direct2D arayüz, kısayol kancaları |
| `crates/core` | Hız okuma, ayarlar, istatistik, başlat/durdur mantığı |

## English

<p align="center">
  <img src="docs/images/main-en.png" width="740" alt="UMTClicker main window in English">
</p>

- Any speed from 0.1 to 300 CPS (`18.9` or `18,9`)
- Toggle (hotkey, default **F6**) or hold (default **side mouse button 1**)
- Left, right or middle button, at the cursor or a fixed point
- Per second or per minute input, adjustable duty cycle
- Frameless dark/light UI with accent colors, snow, always-on-top, sounds and an overlay dot
- Can be opened twice; the second copy has its own settings and hotkey (F7)
- Local usage statistics only; Turkish and English; full keyboard control
- 0% CPU when idle (snow off, or window unfocused)
- Tells you when a new version is out and what changed (asks GitHub once a day; can be turned off,
  never downloads or installs anything)
- Setup asks about a desktop shortcut, sounds, snow, the overlay dot and update notices

The app never clicks its own window. It does not randomize intervals or try to evade anti-cheat.
Many online games forbid auto clickers; check the rules first.

The portable build keeps `UMTClicker.ini` next to the exe; the installed build uses
`%APPDATA%\UMTClicker`. Run as administrator for games that run as administrator; in that case
install for all users, so the file cannot be replaced without administrator rights.
The exe is unsigned, so SmartScreen may warn.

## Lisans / License

[MIT](LICENSE)
