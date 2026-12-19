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

## Logowanie – Client ID z Azure (jednorazowo)
1. Wejdź na https://portal.azure.com → **App registrations** → **New registration**.
2. Nazwa dowolna, typ kont: **Personal Microsoft accounts only**.
3. W **Authentication** włącz **Allow public client flows** = Yes.
4. Skopiuj **Application (client) ID** i wklej w launcherze: *Ustawienia → Client ID*.
5. Nowe aplikacje muszą zostać zatwierdzone przez Mojang do API Minecrafta:
   https://aka.ms/mce-reviewappid – do czasu zatwierdzenia logowanie kończy się błędem 403.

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
