# Teendők a feltöltés előtt

1. Keresés az oldalon (Ctrl+F) – kész
2. Bezárt lap visszahozása (Ctrl+Shift+T) – kész
3. Könyvjelzők átvétele a Chrome-ból – kész
4. Privát ablak (Ctrl+N), reklámszűréssel – kész
5. Alapértelmezett böngésző – kész (telepítés után érdemes beállítani)
6. Telepítő, Start menü-ikon – kész
7. Beállítások: kereső, téma, altatási idő – kész

Fejlesztések:

8. Oldalikonok, áthúzás, rögzítés, némítás – kész
9. Memórialista altatás gombbal – kész
10. Elem elrejtése – kész
11. Olvasó nézet – kész
12. Frissítésjelző – kész, de csak az első GitHub-kiadás után tud mit jelezni
13. ~~SmartScreen visszakapcsolása~~ ✔
14. ~~Kis méretű ablakban az aktív lap is elalszik~~ ✔

Sebességmérés: `node tests/speed.mjs start|tabs|requests|idle`. A mérés szerint nem érte meg: a kész szűrő lemezre mentése (65–80 ms háttérmunkát spórolna), a kérésszűrés gyorsítása (300 kérés 12,5 ms) és a felület frissítéseinek összevonása.

Biztonsági átnézés (2026-12-24):

15. ~~Kattintás nem nyithat cím nélküli (`data:`) lapot~~ ✔
16. ~~Hálózati megosztás címe (`file://gép/…`) nem nyílik meg, mert elküldené a Windows-bejelentkezés adatait~~ ✔
17. ~~„Nem biztonságos” jelzés a titkosítatlan oldalakon~~ ✔
18. ~~A program csak a Windows saját DLL-jeit tölti be, és nem kell hozzá Visual C++ csomag~~ ✔
19. ~~Cím nélküli ablak: logó, lapok és ablakgombok egy sorban~~ ✔

Mindennapi kényelem:

20. ~~Ctrl+1–9: ugrás az adott lapra~~ ✔
21. ~~Nagyítás megjegyzése oldalanként~~ ✔
22. ~~Lapmenü: megkettőzés, a többi és a jobbra lévő lapok bezárása~~ ✔
23. ~~Belépés után felajánlja a jelszó mentését~~ ✔ (sikertelen belépés után is felajánlhatja, ha az oldal közben újratölt)
24. Titkosított kapcsolat előnyben: a motor magától a `https` változatot nyitja meg, ha van. Kódot nem igényelt.

Safari-szerű kinézet és működés (a motor marad WebView2):

25. ~~Letisztult felső sáv, rövid cím középen, „…” menü~~ ✔
26. ~~Erősebb adatvédelem: más webhelyek sütijei, követőkódok a linkekben~~ ✔ (a sütitiltás nem dokumentált beállítás, a `tests/privacy.mjs` figyeli)
27. ~~Olvasólista: „Mentés későbbre”~~ ✔ (csak a címet menti, az oldalt nem)
28. ~~Lapáttekintés (Ctrl+Shift+A), keresővel~~ ✔ (a kép a lap elhagyásakor készül, csak a memóriában; a váltást mérhetően nem lassítja)
29. ~~Lapcsoportok: a fülsáv egyszerre egy csoportot mutat~~ ✔ (egy csoport addig létezik, amíg van benne lap)
30. ~~Kép a képben~~ ✔ (más webhelyről beágyazott videónál nem működik, ott a lejátszó saját gombja kell)
31. ~~Képernyőkép az egész oldalról~~ ✔ (legfeljebb 16 384 képpont magas; az alját hosszabb oldalnál jelzi, hogy lemaradt)
32. ~~Oldalhoz színeződő sáv~~ ✔ (szürke oldalnál és privát ablakban a saját színe marad)
33. ~~Adatvédelmi jelentés a pajzsnál és a kezdőlapon~~ ✔ (csak azt jegyzi meg, kinek ment volna a kérés, azt nem, hogy melyik oldalról)
34. ~~Testreszabható kezdőlap: csempék, választható részek, háttérkép~~ ✔ (a háttérképből csak egy kicsinyített másolat marad meg)
35. ~~Webhely alkalmazásként: saját ablak, ikon és hely a Start menüben~~ ✔ (ugyanaz a menüpont törli; az új ablakban nyíló linkek a böngészőbe kerülnek)
36. ~~Új kinézet: egybefüggő felület, fent a cím, alatta végig a lapok~~ ✔
37. ~~Új név: Moray~~ ✔ (a korábbi Hellbender adatai az első indításkor átköltöznek)
38. ~~Új logó: M és iránytűcsillag egy testben, ezüst és lila fém~~ ✔
39. ~~Stílus a logó színeiben: fekete, ezüst, lila; a privát ablak jégkék~~ ✔
40. ~~Választható lapelrendezés: Külön és Tömör (a Safari Separate és Compact nézete nyomán)~~ ✔ (a Tömör nézetben nincs csillag, a Ctrl+D működik)
41. ~~A menük áttűnés nélkül nyílnak (azzal sötét témában üres fehér dobozok maradtak), és saját szálon futnak; Tömör nézetben a keret az egész lapot fogja körül~~ ✔
42. ~~Lapok kihúzása külön ablakba és visszahúzása (egérrel vagy a lap menüjéből), újratöltés nélkül~~ ✔ (újraindítás után minden lap egy ablakba kerül)
43. ~~Letöltések: gomb a haladással, lista szünettel, folytatással, leállítással, megnyitással; a lap bezárása után is megy tovább~~ ✔ (kilépéskor a lista elfelejtődik, a fájlok maradnak)
44. ~~Feltöltés: a weboldalak fájlválasztója~~ ✔ (a motor adja, próba védi)
45. ~~Beállítások teljes oldalon, témákra osztva, minden beállítás mellett rövid magyarázattal~~ ✔
46. ~~Jelszavak listája a beállításokban, és a mentett belépések felajánlása a bejelentkező oldalakon~~ ✔ (csak kattintásra tölt ki; privát ablakban nem ajánl fel; keretbe ágyazott bejelentkezésnél nem működik)
47. ~~Angol felület a magyar mellett, a Windows nyelve vagy a beállítás szerint~~ ✔ (új nyelvhez egy szótárfájl és a `tr!` szövegei kellenek; a weboldalak jobb gombos menüjét a motor adja, az a Windows nyelvén marad)

Nyitott: nincs digitális aláírás. Egy megnyitott helyi HTML-fájl képei és keretei hálózati megosztásra mutathatnak, ezt nem vizsgáltuk.
48. ~~Sütiablakok elrejtése külön szűrőlistával, kapcsolóval~~ ✔ (nem fogad el semmit; az „elfogadod vagy fizetsz” falak, például a Guardian és a heise oldalán, megmaradnak)
49. ~~Előzmények oldala (Ctrl+H): napokra bontva, keresővel, egyenkénti törléssel~~ ✔ (egy oldal egyszer szerepel, a legutóbbi látogatás napján)
50. ~~Könyvjelzők oldala (Ctrl+Shift+O): mappák, saját nevek, sorrend, keresés; a Chrome mappái is átjönnek~~ ✔ (egy cím csak egy mappában lehet; a mappák név szerint állnak)
51. ~~Saját gyorsbillentyűk a beállításokban~~ ✔ (Ctrl + betű vagy F-billentyű; a másolásé, a beillesztésé, a keresésé és a frissítésé foglalt)
52. ~~Osztott nézet: két lap egymás mellett, húzható elválasztóval~~ ✔ (ablakonként egy pár; újraindítás után nem áll vissza)
53. ~~Bővítmények .zip vagy .crx fájlból: hozzáadás, kikapcsolás, frissítés, törlés~~ ✔ (saját próbabővítménnyel mérve; valódival, pl. Bitwarden vagy Dark Reader, még nem próbáltam. A panel lapon nyílik, és nem tudja, melyik oldalról jöttél. A „debugger” engedélyűt visszautasítja, mert az a mentett jelszavakhoz is hozzáférne)
54. ~~Újraindítás után minden ablak a saját lapjaival, helyén és méretében jön vissza; „Kilépés (minden ablak)” a menüben~~ ✔ (egyenként bezárva csak az utolsó ablak jön vissza; az osztott nézet nem áll vissza)
55. ~~Okos altatás: akkumulátorról, vagy ha a memória 85%-a foglalt, ötször hamarabb alszanak a háttérlapok~~ ✔ (kikapcsolható)
56. ~~Zavartalan nézet (F11): csak az oldal látszik, a sáv felül előjön~~ ✔
57. ~~Médiavezérlő: szünet, léptetés, némítás bármelyik lapra~~ ✔ (ablakonként a saját lapjait mutatja; valódi zeneoldalon még nem próbáltam)
58. ~~Sötét mód minden oldalra, webhelyenkénti kivétellel~~ ✔ (a motor saját megoldása; alapból ki van kapcsolva)
59. ~~Webhelyek engedélyei a beállításokban, visszavonással~~ ✔
60. ~~Gyorskeresés kettős Ctrl-ra: lapok, könyvjelzők, előzmények, parancsok~~ ✔ (kikapcsolható; saját billentyű is adható neki)
61. ~~Gyorsnézet: Shift+kattintásra lebegő oldal~~ ✔ (egyszerre egy; lapváltáskor bezárul)
62. ~~Kiemelés és jegyzet~~ ✔ (a szavai alapján találja meg; beágyazott keretben nem megy, privát ablakban szándékosan nincs)
63. ~~Gyorsabb indulás: a motor a régebbi rajzolójával (Skia Graphite nélkül) 0,1 mp-cel hamarabb indul, 17 MB-tal kevesebbel~~ ✔ (510 → 400 ms; a görgetés ugyanolyan sima. NVIDIA kártyán mérve)
64. ~~A háttérlapok 1–2 perc után visszaadják a RAM nagy részét, de futnak tovább~~ ✔ (5 valódi oldal: 1050 → 340 MB RAM; a lefoglalt memória nem csökken, a visszaváltás kb. 8 ms-mal hosszabb)
65. ~~A teljes kód átnézése, a talált hibák javítása~~ ✔ (a motor összeomlása után magától újraindul a lapjaiddal; a zoom, az elrejtett elemek, a világosan hagyott webhelyek és a törölt kiemelések minden ablakban követik egymást; a javaslatok közül törölt oldal nem nyitható vissza)
66. ~~Mentett belépés felajánlása beágyazott keretben is~~ ✔ (a keret saját webhelyének adataival, a sáv kiírja, melyikével; origó nélküli, `sandbox` keret nem kaphat. Keretben lévő keretnél és shadow DOM-ban nem megy; ha a belépés után az egész oldal vált, a mentést nem kínálja fel)
67. ~~Takarékos mód: egy kapcsoló a „…” menüben, a beállításokban és a gyorskeresésben; a háttérlapok 1 perc után alszanak, 3 után elengedik a memóriát~~ ✔ (10 valódi oldal, 4 perc után: 661 → 255 MB RAM, a lefoglalt 1438 → 501 MB; egy mérés. Az elengedett lap újratölt, a görgetés helye és a „vissza” elvész)
68. ~~A kijelölt cím átlátszott a webhely neve mögött, ha az oldalra kattintottál~~ ✔ (a kijelölésnek saját színe van, ezért az átlátszó szöveg is látszott)
69. ~~Egyetlen webhely tárolt adatainak törlése (Beállítások → Adatvédelem, gyorskeresés)~~ ✔ (a TikTok csak a mindennapi profilban maradt üres, privát ablakban megnyílt; a pontos okát nem láttam. Sütik, tárolt adatok, service worker; a gyorsítótár csak egészben üríthető. A webhelynek az a része, amely süti nélkül tárolt valamit, külön törlendő)
70. ~~Nyomtatás a „…” menüből és a gyorskeresésből; a Ctrl+P a címsorból is~~ ✔ (addig csak akkor ment, ha az oldalon állt a kurzor). Valódi bővítményekkel próbálva: Dark Reader 4.9.138, uBlock Origin Lite 2026.1223.54; a Bitwarden 2026.11.2 megnyílik, belépve nem próbáltam. `cargo audit`: nincs ismert sebezhetőség
71. ~~Egykattintásos frissítés~~ ✔ (az „Új változat” gomb letölti, P-256 aláírással ellenőrzi, kicseréli a programot, és visszahozza a lapokat; az aláírás a verziószámra is szól. A 0.3.5-öt és a régebbieket még kézzel kell frissíteni)
72. ~~A memóriáját elengedő lap újratöltéskor ott folytatódik, ahol abbahagytad~~ ✔ (csak ha maga az oldal görög; a program újraindítása után a lap tetejéről indul)
73. ~~Biztonsági mentés egyetlen, jelszóval védett fájlba, és visszatöltés (Beállítások → Biztonsági mentés)~~ ✔ (AES-256-GCM, PBKDF2; az előzmények, a nyitott lapok és a sütik nincsenek benne; üres könyvjelzőmappa kimarad)
74. ~~Hiba jelentése (Beállítások → Névjegy): kitölthető, kimásolható szöveg a verziókkal~~ ✔ (magától semmit nem küld; statisztika szándékosan nincs)
75. ~~Global Privacy Control: „ne adják el az adataimat” jelzés minden webhelynek~~ ✔ (Beállítások → Adatvédelem; az ezután nyitott lapokra érvényes)
76. ~~Nemrég bezárt lapok a kezdőlapon; lapok rendezése webhely szerint (lap menüje, gyorskeresés)~~ ✔
77. ~~Olvasó nézet beállításai: betűméret, betűtípus, háttér~~ ✔ (a választást a Moray kérdezi meg az oldaltól, az oldal nem kap parancscsatornát)
78. ~~Függőleges lapok: harmadik elrendezés, keskeny vagy széles oszlop~~ ✔
79. ~~Lehúzásra frissítés érintőpadon~~ ✔ (a motor nem jelzi az ujj felemelését, ezért rövid szünet számít annak; valódi érintőpadon még nem próbált)
80. ~~Szólj, ha változik: egy oldal vagy egy része naponta megnézve~~ ✔ (csak amíg a Moray fut; a biztonsági mentésben nincs benne)
81. ~~Egy felugró ablak elrejtése az oldal többi ablakát is eltüntette (Twitch: a belépés gombja nem csinált semmit)~~ ✔ (a szabály az ablak tartalmát is nézi; a régebben elrejtett elemeket vissza kell hozni)
82. ~~Az „Új változat” gomb akár egy nappal a kiadás után jelent csak meg~~ ✔ (legfeljebb óránként kérdezi a GitHubot, indításkor is)
