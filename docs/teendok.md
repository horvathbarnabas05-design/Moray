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

Nyitott: nincs digitális aláírás. Egy megnyitott helyi HTML-fájl képei és keretei hálózati megosztásra mutathatnak, ezt nem vizsgáltuk.
