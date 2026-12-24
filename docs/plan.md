# Hellbender: könnyű böngésző Rustban, Windowsra

## Context

Saját, napi használatra alkalmas böngészőt szeretnél, ami jól fut és nem eszi meg a 15,7 GB RAM-ot.

**Amit te döntöttél el:** napi fő böngésző; WebView2 motor Rust kerettel; reklámblokkoló, alvó fülek, könyvjelző és előzmény kell; Netflix/Spotify (DRM) nem követelmény. Ha a Google-belépés nem megy, megállunk és újratervezünk.

**Korlát:** egy aktív oldal nagyjából annyi memóriát kér, mint Edge-ben, mert ugyanaz a motor. A megtakarítás az alvó fülekből, a reklámszűrésből és a vékony keretből jön. Publikált összehasonlító mérést nem találtunk, ezért magunk mérünk.

## Név: Moray (korábban Hellbender, még előbb Szunya)

A moray a muréna angol neve: mozdulatlanul lapul az üregében, aztán lecsap. A crates.io-n szabad, és a GitHub-keresés nem talált ilyen nevű böngészőt (2026-12-24). Védjegyet és domaint nem néztünk.

## Skillek és pluginok

Csillagok a GitHub API-ból, 2026-12-24.

| Repó | ★ | Mire kell | Döntés |
|---|---:|---|---|
| [anthropics/claude-plugins-official](https://github.com/anthropics/claude-plugins-official) (`rust-analyzer-lsp`) | 50 510 | Típushibák és hivatkozások kódolás közben | Telepítjük |
| [leonardomso/rust-skills](https://github.com/leonardomso/rust-skills) | 885 | 268 Rust-szabály: ownership, async, unsafe, memória | Telepítjük |
| [trailofbits/skills](https://github.com/trailofbits/skills) (`rust-review`) | 9 116 | Biztonsági átnézés; a WebView2-hívások `unsafe` kódok | Telepítjük a 4. lépés előtt |
| [obra/superpowers](https://github.com/obra/superpowers) | 342 910 | Tervezés, tesztelés, hibakeresés | Már megvan |
| [painhardcore/blazing-rust](https://github.com/painhardcore/blazing-rust) | 19 | Mérésre épülő gyorsítás | Csak ha a mérés gondot mutat; nagyon új |
| [dchuk/claude-code-tauri-skills](https://github.com/dchuk/claude-code-tauri-skills) | 36 | Tauri | Kihagyjuk: nem Taurit használunk, nincs licence |

Gyanúsan gyorsan nőtt, ezért kihagyjuk: morganlinton/BeautifulRust (2 384 ★ két hónap alatt), EL4CTEO/fast-anything (8 201 ★ egy hónap alatt). Kifejezetten wry- vagy WebView2-skillt nem találtunk; ott a Context7 és a hivatalos dokumentáció segít.

## Építőelemek

| Repó | ★ | Szerep |
|---|---:|---|
| [tauri-apps/wry](https://github.com/tauri-apps/wry) | 5 108 | WebView2 Rustból; van benne közös környezet és közvetlen COM-hozzáférés |
| [tauri-apps/tao](https://github.com/tauri-apps/tao) | 2 256 | Ablak és eseménykezelés |
| [brave/adblock-rust](https://github.com/brave/adblock-rust) | 3 037 | A Brave szűrőmotorja (MPL-2.0) |
| [rusqlite/rusqlite](https://github.com/rusqlite/rusqlite) | 4 632 | Előzmény és könyvjelző |
| [wravery/webview2-rs](https://github.com/wravery/webview2-rs) | 74 | A wry is ezt használja; altatáshoz és kérésszűréshez kell |

## Megközelítések

- **WebView2 + Rust keret (választott):** az oldalak úgy működnek, mint az Edge-ben, a motort a Windows frissíti. A motor maga nem Rust.
- **Servo (39 129 ★):** szinte teljesen Rust, de 0.x verzió, napi használatra kockázatos.
- **Chromium/CEF (cef-rs, 504 ★):** teljes kontroll, de nekünk kellene csomagolni és biztonságilag frissíteni.

## Felépítés

- `src/main.rs`: ablak, eseményhurok, gyorsbillentyűk (Ctrl+T/W/L/Tab)
- `src/tabs.rs`: fülek állapota: aktív → alvó → elengedett
- `src/block.rs`: szűrőlisták és kérésszűrés
- `src/store.rs`: SQLite; előzmény, könyvjelző, munkamenet
- `ui/index.html`: fülsáv és címsor, keretrendszer nélkül

Szabályok:
- Minden fül egyetlen közös WebView2-környezetet használ (Microsoft-ajánlás a RAM miatt).
- **Alvás:** 5 perc háttér után elrejtés és `TrySuspend`. **Elengedés:** 30 perc után a webview törlődik, csak cím és URL marad; kattintásra újratölt. Az időket én javaslom, állandóként könnyen átírhatók.
- Nem engedünk el fület, ha hang szól benne, vagy ha gépeltél az oldalon; így nem vész el kitöltött űrlap.
- A böngésző parancsait csak a saját fülsávunk hívhatja, weboldal soha. A SmartScreen bekapcsolva marad.
- A felület is webview, mert ez a legkevesebb kód. Ha a mérés szerint túl sokba kerül, natív fülsávra cseréljük.

**Nem része az első verziónak:** bővítmények, szinkronizálás, fordító, DRM, macOS/Linux, automatikus frissítő.

## Lépések

0. **Környezet.** Projektmappa kiválasztása veled, git init. Rust (legalább 1.92) és Visual Studio C++ Build Tools telepítése, külön engedéllyel. Több GB helyet kér; most 27,9 GB szabad. Utána a skillek.
1. **Próba, döntési pont.** Egyablakos, eldobható program. Te belépsz a Google-fiókodba (a jelszót csak te írod be), majd Gmail, YouTube és a bankod kipróbálása. **Ha a Google nem enged be, itt megállunk.** A Microsoft dokumentációja szerint tiltják, tehát ez valós kockázat. Álcázással nem kerüljük meg.
2. **Alapböngésző.** Fülek, címsor kereséssel, vissza/előre, letöltés; az új ablakok új fülön nyílnak.
3. **Alvó fülek** (kész) és a RAM-mérő szkript.
4. **Reklámblokkoló** (kész). EasyList, EasyPrivacy és hufilter helyi gyorsítótárral; oldalanként kikapcsolható.
2b. **Jelszavak** (kész). DPAPI-val titkosított fájl, kitöltés kattintásra, CSV export és import.
5. **Könyvjelző, előzmény, munkamenet-visszaállítás** (kész). Keresés a címsorból.
6. **Kiadás** (előkészítve, feltöltés még nincs). Méretre optimalizált build, `rust-review` átnézés, ikon.

Minden lépés végén futó program és egy commit. A kódolás előtt minden lépéshez részletes feladatlista készül a `superpowers:writing-plans` skillel.

## Ellenőrzés

- `cargo test`: fülállapot-váltások (hang és gépelés kivétele is), szűrési döntések, adatbázis-műveletek.
- `cargo clippy -- -D warnings` tiszta.
- Kézi próba valódi oldalakon: Gmail, YouTube, bank, letöltés, felugró ablak.
- **RAM-mérés:** ugyanaz a 10 oldal Hellbenderben és a mostani böngésződben, a teljes folyamatfa privát memóriájával, induláskor, 10 és 35 perc után. Javasolt cél: 35 perc után legalább 40%-kal kevesebb. Ez cél, nem ígéret; az Edge is altat füleket.

### Mérés, 2026-12-24

`node tests/ram.mjs`, 10 valódi oldal, privát memória, rövidített altatási idővel (25 és 50 mp):
Chrome 2017 MB; Hellbender ébren 2070 MB, 9 alvó füllel 1715 MB, 8 elengedettel 650 MB.
A Chrome fél perc után lett mérve, a saját memóriakímélője addig nem lépett működésbe.
