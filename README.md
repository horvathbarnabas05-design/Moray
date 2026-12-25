<img src="ui/icon.svg" width="96" alt="">

# Moray

*A lightweight Windows browser: a Rust shell around WebView2 that puts background tabs to sleep. The interface is in Hungarian.*

Könnyű böngésző Windowsra. A keret Rustban készült, az oldalakat a Windows WebView2 motorja (Chromium) jeleníti meg, amelyet a Windows frissít.

## Mit tud

- **Letisztult felső sáv:** fent a cím és a gombok, alatta végig a lapok, egyetlen egybefüggő felületen. A címsorban csak a webhely valódi neve látszik, kattintásra a teljes cím. A ritkábban használt dolgok a „…” menüben vannak.
- **Kétféle lapelrendezés:** a Külön nézetben a lapok a cím alatt, saját sorban állnak. A Tömör nézetben minden egy sorba kerül, az aktív lap maga a címsor, és több hely jut az oldalnak. A beállításokban két kis képből választható.
- **Színeződő sáv:** a felső sáv átveszi a webhely színét, és a felirat minden színen olvasható marad. A beállításokban kikapcsolható.
- **Alvó fülek:** a háttérben lévő fül 5 perc után elalszik (állítható), 30 perc után elengedi a memóriát, és kattintásra újratölt. Nem alszik el, amiben hang szól vagy letöltés fut, és megmarad, amibe szöveget írtál. Ha kis méretre teszed az ablakot, a látható lap is elalszik, és visszanyitáskor ott folytatja, ahol abbahagyta.
- **Reklámszűrés:** a Brave szűrőmotorja az EasyList, az EasyPrivacy és a hufilter listával. A YouTube videóreklámjait is kiveszi, és a görgetés közben betöltődő reklámhelyeket is elrejti. A pajzsnál oldalanként kikapcsolható.
- **Több ablak:** egy lapot a sávból kihúzva saját ablakot kap, egy másik ablak lapsávjára ejtve pedig oda költözik. Közben nem tölt újra: a videó megy tovább, a félig kitöltött űrlap megmarad. A lap jobb gombos menüjéből is megy.
- **Letöltések:** az első letöltéskor megjelenik egy gomb, rajta a haladással. Kattintásra lista nyílik: szünet, folytatás, leállítás, megnyitás, mappa. A letöltés akkor is megy tovább, ha bezárod a lapját; kilépés előtt a böngésző rákérdez.
- **Memórialista:** a „…” menüből nyílik, megmutatja, melyik lap mennyi memóriát használ, és egy kattintással elaltatja, amelyik nem kell.
- **Lapfülek:** oldalikonok, áthúzás egérrel, némítás a hangszóró ikonnal. Jobb gombbal a fülön: rögzítés, megkettőzés, a többi vagy a jobbra lévő lapok bezárása.
- **Nagyítás:** minden oldal megjegyzi, mekkorára állítottad.
- **Elem elrejtése:** kattints egy zavaró dobozra, és azon az oldalon többé nem jelenik meg. Bármikor visszahozható.
- **Olvasó nézet:** csak a cikk szövege és képei.
- **Könyvjelzők és előzmények:** keresés a címsorból. A Chrome könyvjelzői egy gombbal átvehetők. Az előzmény 90 napig marad meg.
- **Lapáttekintés:** az összes lap kis képekben, keresővel (Ctrl+Shift+A).
- **Lapcsoportok:** elnevezett csoportok, például Munka és Suli; a fülsávban mindig csak az egyik látszik. Létrehozás a fülek menüjéből vagy a lapáttekintésből.
- **Olvasólista:** a „Mentés későbbre” bezárja a lapot, és a kezdőlapra teszi a címét. Megnyitáskor lekerül onnan.
- **Adatvédelem:** a megnyitott oldalba ágyazott más webhelyek nem kapnak és nem hagynak sütit, a linkekről pedig lekerülnek a követőkódok (`utm_…`, `fbclid`, `gclid` és társaik). A pajzs mindkettőt kikapcsolja az adott oldalon, a sütiket a következő indítástól.
- **Kép a képben:** a videó kis ablakban megy tovább, amíg mást csinálsz. A lapja közben nem alszik el.
- **Képernyőkép az egész oldalról:** az oldal teljes hosszában, PNG-be mentve.
- **Adatvédelmi jelentés:** a pajzsra kattintva látszik, hány reklám- és követőkérést állított meg az oldalon, és melyik cégtől. A kezdőlap az elmúlt 30 napot összesíti.
- **Testreszabható kezdőlap:** könyvjelzők nagy ikonokkal, saját háttérkép, és te döntöd el, melyik rész látszik.
- **Webhely alkalmazásként:** egy oldal saját ablakot és ikont kap a Start menüben, fülek nélkül.
- **Privát ablak:** nem ment előzményt, a sütiket és a belépéseket bezáráskor elfelejti. A reklámszűrés ott is működik.
- **Lapok visszaállítása** újraindítás vagy összeomlás után.
- **Jelszavak:** belépés után felajánlja a mentést. Ha egy bejelentkező oldalhoz van mentett belépésed, magától felajánlja, és kattintásra kitölti. A beállításokban az összes megnézhető, kereshető és törölhető. Import és export a Chrome, az Edge és a Firefox CSV-formátumában.
- **Alapértelmezett böngésző** lehet: a beállítások Névjegy részében vehető fel a Windows böngészőlistájára. Visszavonás: `moray.exe --unregister`.
- **Kezdőlap:** az új lapon a könyvjelzők és a legutóbbi oldalak várnak.
- **Beállítások:** a „…” menüből teljes oldalon nyílnak, témákra osztva: megjelenés, kezdőlap, kereső (Google, DuckDuckGo, Bing, Brave), adatvédelem, letöltések helye, altatási idő, jelszavak.
- **Felugró ablakok tiltása:** új ablak csak kattintásra nyílik.

| Billentyű | |
|---|---|
| Ctrl+T, Ctrl+W | új lap, lap bezárása |
| Ctrl+N | privát ablak |
| Ctrl+Shift+T | bezárt lap visszahozása |
| Ctrl+Tab, Ctrl+Shift+Tab | váltás a lapok között |
| Ctrl+1–8, Ctrl+9 | ugrás az adott lapra, az utolsóra |
| Ctrl++, Ctrl+-, Ctrl+0 | nagyítás, kicsinyítés, eredeti méret |
| Ctrl+L | címsor |
| Ctrl+D | könyvjelző |
| Ctrl+F | keresés az oldalon |

## Memória

Tíz valódi oldallal, privát memória, 2026. december 24-én:

| | |
|---|---:|
| Chrome | 2017 MB |
| Moray, minden fül ébren | 2070 MB |
| Moray, 9 fül alszik | 1715 MB |
| Moray, 8 fül elengedve | 650 MB |

Egyetlen mérés, rövidített altatási idővel (25 és 50 másodperc). A Chrome fél perc után lett mérve, a saját memóriakímélője addig nem lépett működésbe. Megismételhető: `node tests/ram.mjs`.

## Telepítés

Indítsd el a `moray-setup.exe` fájlt. Csak a te felhasználódnak telepít (`%LOCALAPPDATA%\Programs\Moray`), rendszergazdai jog nem kell hozzá, és a Start menübe kerül. Frissíteni ugyanígy lehet. Eltávolítás: Windows beállítások → Alkalmazások. Az adataid ilyenkor megmaradnak.

A program nincs digitálisan aláírva, ezért letöltés után a Windows figyelmeztethet.

## Fordítás

Kell hozzá Windows 10 vagy 11, [Rust](https://rustup.rs) 1.92 vagy újabb, és a Visual Studio C++ Build Tools.

```powershell
cargo build --release
```

A program a `target\release\moray.exe` fájlba kerül. A telepítő ugyanez a fájl más néven:

```powershell
Copy-Item target\release\moray.exe target\release\moray-setup.exe
```

## Tesztek

```powershell
cargo test
cargo build
node tests/smoke.mjs
```

A `tests` mappa többi próbája ugyanígy indítható. A valódi böngészőt vezérlik, átmeneti profillal, és Node.js 22 vagy újabb kell hozzájuk.

## Hol vannak az adataid

Minden a gépeden marad, a `%LOCALAPPDATA%\Moray` mappában. A böngésző magától a szűrőlistákat tölti le, és naponta megkérdezi a GitHubot, van-e új változat. A titkosítatlan oldalakat piros „Nem biztonságos” felirat jelzi. A veszélyes oldalak ellen a Microsoft SmartScreen véd, ez a megnyitott címek egy részét ellenőrzésre elküldheti a Microsoftnak. A jelszavakat a Windows titkosítja a felhasználói fiókodhoz (DPAPI); aki a bejelentkezett gépedhez hozzáfér, a beállításokban megnézheti őket. Az előzmények és a könyvjelzők nincsenek titkosítva. Az exportált CSV-ben a jelszavak olvashatók, ezért használat után töröld.

## Korlátok

- Nincs bővítmény, szinkronizálás és automatikus frissítés. Ha a GitHubon új változat van, a lapsávban megjelenik egy gomb, amely a letöltés oldalára visz.
- Az olvasó nézet a bekezdésekből találja meg a cikket, ezért szokatlan felépítésű oldalon kihagyhat részeket.
- Az elrejtett elem újra megjelenhet, ha az oldal minden látogatáskor átnevezi a részeit.
- Ha a YouTube változtat a reklámjain, a szűrést is frissíteni kell. A cikknek álcázott, fizetett tartalmat nem mindig rejti el.
- A beágyazott webhelyek sütijeinek tiltását a WebView2 egy nem dokumentált beállítása végzi. Ha egy motorfrissítés megváltoztatja, a `node tests/privacy.mjs` jelzi.
- A külön felugró ablakokban nincs reklámszűrés.

## Licenc

[MIT](LICENSE). A függőségek saját licencük alatt állnak, köztük az [adblock-rust](https://github.com/brave/adblock-rust) MPL-2.0 alatt.
