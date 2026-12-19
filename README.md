# Rust Launcher

Prosty launcher do Minecraft: Java Edition napisany w Rust (egui).

**Strona:** https://w33dzior.github.io/rust-launcher/ ·
**Pobierz:** [RustLauncher.exe](https://github.com/w33dzior/rust-launcher/releases/latest/download/RustLauncher.exe)

> Nie jest oficjalnym produktem Minecraft. Nie jest zatwierdzony ani powiązany z Mojang ani Microsoft.

## Co umie
- logowanie kontem Microsoft (device code), automatyczne odświeżanie sesji
- lista wszystkich wersji Mojang (release / snapshot / beta / alpha)
- pobieranie jara klienta, bibliotek, natywnych .dll i assetów (równolegle, z weryfikacją SHA1)
- automatyczne pobieranie właściwej Javy od Mojang (Java 8 / 17 / 21 / 25 – zależnie od wersji)
- ustawienie RAM, log gry w oknie

Dane trzyma w `%APPDATA%\.rustlauncher` (świat i opcje gry w `minecraft\`).

## Logowanie
Gracz niczego nie konfiguruje: klika **Zaloguj kontem Microsoft** i wpisuje kod na stronie Microsoftu.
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

Test pobierania (bez logowania, ściąga ~0,5–1 GB):
```powershell
cargo test --release -- --include-ignored --nocapture
```
