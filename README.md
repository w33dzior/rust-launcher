# Rust Launcher

Launcher do Minecraft: Java Edition. Zaplecze w Rust, interfejs w Tauri (HTML/CSS w folderze `ui/`).

**Strona:** https://w33dzior.github.io/rust-launcher/ ·
**Pobierz:** [RustLauncher.exe](https://github.com/w33dzior/rust-launcher/releases/latest/download/RustLauncher.exe)

> Nie jest oficjalnym produktem Minecraft. Nie jest zatwierdzony ani powiązany z Mojang ani Microsoft.

## Co umie
- **instancje**: osobne gry z własną wersją, modami, światami i ustawieniami RAM
- **Fabric**: instalacja loadera modów jednym kliknięciem
- **Mody z Modrinth**: wyszukiwanie, kategorie, sortowanie i instalacja jednym kliknięciem razem z wymaganymi
  zależnościami (np. Fabric API); w instancji mody włączasz, wyłączasz i usuwasz (do `mods-usuniete`)
- **Statystyki**: czas gry dziennie, podział na instancje, pora dnia, najdłuższa sesja, seria dni
  z rzędu (zakresy 7/30/90 dni i cały czas); historia sesji w `sessions.jsonl`
- tło karty z twojego najnowszego zrzutu ekranu z gry (F2), a bez zrzutów – pikselowy krajobraz
- logowanie kontem Microsoft (device code), automatyczne odświeżanie sesji
- lista wersji Mojang (wydania i snapshoty)
- pobieranie jara klienta, bibliotek, natywnych .dll i assetów (równolegle, z weryfikacją SHA1)
- automatyczne pobieranie właściwej Javy od Mojang (Java 8 / 17 / 21 / 25 – zależnie od wersji)
- log gry w oknie

Dane trzyma w `%APPDATA%\.rustlauncher`: każda instancja ma folder w `instances\`, usunięte trafiają do `usuniete\`.

## Logowanie
Gracz niczego nie konfiguruje: klika **Zaloguj się** i wpisuje kod na stronie Microsoftu.
Client ID aplikacji jest wbudowany w launcher (`DEFAULT_CLIENT_ID` w `src/config.rs`) – nie jest tajny,
każdy launcher ma swój.

Jeśli logowanie kończy się błędem **403**, Mojang nie zatwierdził jeszcze tego Client ID w API Minecrafta.
Po zatwierdzeniu zacznie działać u wszystkich bez aktualizacji launchera.

### Własna kompilacja z własnym Client ID (tylko dla forków)
1. https://portal.azure.com → **Rejestracje aplikacji** → **Nowa rejestracja**, typ kont: **Tylko konta osobiste**.
2. **Uwierzytelnianie** → **Zezwalaj na przepływy klientów publicznych** = Tak.
3. Wpisz swój identyfikator aplikacji w `DEFAULT_CLIENT_ID` albo w launcherze: *Ustawienia → Zaawansowane*.
4. Złóż wniosek o dostęp do API Minecrafta: https://aka.ms/mce-reviewappid

## Budowanie
```powershell
cargo build --release
```
Jeśli ścieżka projektu jest bardzo długa (błąd linkera LNK1104), ustaw krótszy katalog:
`$env:CARGO_TARGET_DIR = "C:\rl-target"`.

Wymaga WebView2 (jest w Windows 10/11). Test pobierania wersji vanilla i Fabric (bez logowania, ściąga ~0,5–1 GB):
```powershell
cargo test --release -- --include-ignored --nocapture
```
