# Home Control

Snelle Android-app voor Home Assistant, geschreven in Rust (interface met Slint, geen WebView).

- **Thuis**: volledig zelf in te richten met blokken (begroeting, nu speelt, scènes, eigen groepen, nu aan, ruimtes);
  groepen als tegels, klein, groot of lijst; alles te verplaatsen, verbergen en verwijderen
- **Ruimtes** per verdieping, met temperatuur en wat er aan staat; ruimteblad met alle apparaten en "lampen aan/uit"
- **Media**: album-art met kleuren uit de hoes, bediening, volume, bron kiezen (Spotify/Sonos/…)
- **Detailblad** per soort apparaat: lampen (helderheid, kleurtemperatuur, kleur, effecten), klimaat (doeltemperatuur,
  modi, ventilator, lamellen), zonwering, sloten, stofzuigers, alarm, keuzes, getallen, tekst, updates, camera's,
  weer met verwachting, grafiek van 24 uur, geschiedenis en kenmerken
- **Assist**: praat met je Home Assistant
- **Meer**: meldingen van HA, logboek, automatiseringen/scripts/scènes, personen, lijstjes, energie, updates, alle apparaten
- **Snelle tegels** (5) en een **startschermwidget** om lampen, airco en scènes te bedienen zonder de app te openen
- **Telefoon koppelen** als Mobile App-apparaat: meldingen via `notify.mobile_app_*` (eigen websocket, geen Google)
  met actieknoppen, en batterijsensoren
- Inloggen met gebruikersnaam/wachtwoord (ook 2FA) of een langlevend token; automatische updates via GitHub Releases

## Bouwen
```sh
./android/build.sh          # Rust (cargo-ndk, NDK 30) + Gradle → android/app/build/outputs/apk/release/
cargo run                   # desktopversie om snel te testen
cargo test --lib
```
Push naar `main` → GitHub Actions bouwt `HomeControl.apk` en zet hem in Releases (secrets `HOMECONTROL_*`).

Iconen: [Material Design Icons](https://pictogrammers.com/library/mdi/) (Apache 2.0), zie `assets/MDI-LICENSE`.
