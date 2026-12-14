# deew config

<p align="center"><a href="https://github.com/pcrlnd/deew/blob/main/docs/config.md">English</a>
 • <a href="https://github.com/pcrlnd/deew/blob/main/docs/config_hu.md">Magyar</a></p>

A config fájl a `config.toml`, a deew futtatható fájlja mellett. Minden benne lévő érték alapértelmezés: minden kulcsot, aminek van parancssori opciója, az az opció felülír egy futtatásra, és minden kihagyott kulcsnál a program saját alapértéke érvényes (csak a `config_version`, a `logo`, a `summary_sections` és a `[defaults]` a `[defaults.bitrates]`-szel kötelező).

## Tartalom
- [Hol van a config és hogyan kezeld](#hol-van-a-config-és-hogyan-kezeld)
- [Legfelső szintű kulcsok](#legfelső-szintű-kulcsok): [config_version](#config_version), [logo](#logo), [summary_sections](#summary_sections)
- [\[defaults\]](#defaults):
  [pipe](#pipe), [max_instances](#max_instances), [temp_path](#temp_path), [output_path](#output_path), [output_to_input](#output_to_input), [output_template](#output_template),
  [ddp_mode](#ddp_mode), [ddp_atmos_mode](#ddp_atmos_mode), [ac4_ims_mode](#ac4_ims_mode),
  [surround_phase_shift](#surround_phase_shift), [surround_3db_attenuation](#surround_3db_attenuation), [low_pass_filter](#low_pass_filter),
  [truehdd_warp_mode](#truehdd_warp_mode), [truehdd_bed_conform](#truehdd_bed_conform), [truehdd_fill_gaps](#truehdd_fill_gaps)
- [\[defaults.bitrates\]](#defaultsbitrates)
- [\[gui_web\]](#gui_web) és [\[gui_web.web_users\]](#gui_webweb_users)

## Hol van a config és hogyan kezeld
- A `config.toml` a deew futtatható fájlja mellett van (a deew-gui és a deew-web annak a CLI-nek a configját használja, amelyiket futtatják). macOS-en, ha a `deew-gui.app` az Applications mappában van, a `~/Library/Application Support/deew/` mappában.
- A `deew -c` / `deew --config` megmutatja a helyét és a jelenlegi configot.
- A `deew -gc` / `deew --generate-config` új alapértelmezett configot ír, felülírás előtt rákérdez (a `-np` kihagyja a kérdést, a régi fájlt ilyenkor felülírja).
- Az első futtatáskor, ha nincs config, a deew létrehozza az alapértelmezettet és megáll, hogy megnézhesd az első encode előtt.
- A `deew -lb` / `deew --list-bitrates` kilistázza, milyen bitrate-eket tud a DEE az egyes formátumokhoz (a [defaults.bitrates](#defaultsbitrates) érvényes értékei), a `deew -pl` megmutatja a [logo](#logo) változatait.
- A hiányzó kulcs a program alapértékét kapja, az érvénytelen értékű kulcs hibával állítja meg a deew-et, a hiba megnevezi a kulcsot. Az ismeretlen kulcsokat figyelmen kívül hagyja.

## Legfelső szintű kulcsok

### config_version
`config_version = 2`

A fájl formátuma. A deew a 2-es verziót olvassa. A nélküle lévő fájl v1 config, a deew automatikusan átalakítja erre a formátumra (a régi fájl `config_v1.toml` néven megmarad); bármilyen más szám hiba (`unsupported config_version N`). Ne változtasd.

### logo
`logo = 1`

Az ASCII logó, amit a deew egy encode elején kiír. `1`-`3` kiválaszt egy változatot, `0` kikapcsolja. Alapérték: `1`. A `deew -pl` / `deew --print-logos` megmutatja az összeset. Nincs parancssori felülbírálás.

### summary_sections
`summary_sections = ['input_info', 'output_info', 'other']`

Az összefoglaló táblázat mely részei jelennek meg egy encode indulása előtt. Nevek listája, egy rész akkor jelenik meg, ha a neve benne van a listában. A részek a listád sorrendjében íródnak ki, egy név csak egyszer szerepelhet, az ismeretlen név hiba. A `[]` egyáltalán nem mutat összefoglalót.

| név | mit mutat |
|:--|:--|
| `deew_info` | a deew verzióját és a legfrissebb kiadást |
| `binaries` | a talált programokat (ffmpeg, DEE, truehdd, ...) a verziójukkal és a legfrissebbel |
| `input_info` | a bemeneteket: forrás, csatornák, bitmélység, fájlok száma |
| `output_info` | mi lesz kiírva: formátum, profil, csatornák, bitrate, dialnorm, mappa, fájlnevek |
| `other` | max instances, piping, truehdd / harletty beállítások, delay, temp útvonal |

Alapérték: `input_info`, `output_info`, `other`. Nincs parancssori felülbírálás.

## [defaults]
Az értékek, amiket a deew használ, ha nem adod meg a hozzájuk tartozó opciót.

### pipe
`pipe = 'auto'`

Az ffmpeg dekódolt hangja közvetlenül a DEE-be megy (pipe), vagy előbb egy temp `.wav` fájlon keresztül. A pipe gyorsabb és nem kell hozzá temp hely. DD-hez, DDP-hez, AC4-hez, AAC-hez és a `-mo`-hoz használható.
- `'auto'` (alapérték): Linuxon és macOS-en mindig pipe; Windowson csak amíg 2-nél kevesebb encode fut egyszerre, mert a DEE named pipe-ja sokkal lassabb, ha több encode fut párhuzamosan (azok a temp `.wav`-ot használják).
- `'always'`: mindig a pipe.
- `'never'`: soha nem pipe, akkor használd, ha a pipe gondot okoz a gépeden.

A régi configok `true` / `false` értéket használtak; ezek még működnek (a `true` `'auto'`, a `false` `'never'`). Felülbírálás egy futásra: `-p` / `--pipe auto|always|never`.

### max_instances
`max_instances = '50%'`

Hány encode fut egyszerre (több bemenetnél). Egy szám (`4`) annyi encode, a százalékjeles szöveg (`'50%'`) a CPU szálainak ekkora hányada: a `'50%'` 8 szálas CPU-n 4. Egy DEE 2 szálat tud használni, így a `'50%'` az összes szálat ki tudja használni. Az eredmény 1 és a szálak száma közé van szorítva. Példák: `1` (egyesével), `4`, `'50%'`, `'100%'`. Alapérték: `'50%'`. Felülbírálás egy futásra: `-in` / `--instances`.

### temp_path
`temp_path = ''`

Az ideiglenes fájlok mappája (dekódolt `.wav`-ok, a DEE munkamappái, logok). Üresen (alapérték) a deew futtatható fájlja melletti `temp` mappa. Egyébként abszolút útvonal, vagy az **aktuális mappához** viszonyított útvonal, ahonnan a deew-et futtatod (nem a deew-hez vagy a confighoz viszonyítva). A mappa létrejön, ha hiányzik. Gyors meghajtóra tedd, elegendő szabad hellyel (egy dekódolt 7.1 TrueHD több GB is lehet). Felülbírálás egy futásra: `-tp` / `--temp-path DIRECTORY` (teljes súgó, `-fh`); az összefoglaló "Temp path" sora a ténylegesen használt útvonalat mutatja.

### output_path
`output_path = ''`

A mappa, ahová a kész fájlok kerülnek. Üresen (alapérték) az aktuális mappa (a deew-gui-ban és a deew-webben: a home mappád, `/home/user`, `C:\Users\user`, ...). A mappa létrejön, ha hiányzik. Felülbírálás egy futásra: `-o` / `--output DIRECTORY`. Az [output_to_input](#output_to_input) felülírja.

### output_to_input
`output_to_input = false`

A `true` minden kimenetet a bemenete mellé ment, akármit mond az [output_path](#output_path) vagy a `-o`. Alapérték: `false`. Egy futásra bekapcsolhatod: `-oi` / `--output-to-input` (ez a `-o`-t is felülírja).

### output_template
`output_template = '{stem}'`

Az egyes kimeneti fájlok neve a kiterjesztés nélkül (azt a deew teszi hozzá: `.ec3`, `.ac3`, `.thd`, `.ac4`, `.m4a`, ...). Helyettesítők:

| helyettesítő | érték |
|:--|:--|
| `{stem}` | a bemenet neve kiterjesztés és delay címke nélkül |
| `{name}` | a bemenet neve kiterjesztés nélkül, a delay címkével |
| `{format}` | a formátum: `ddp`, `thd`, `ac4`, ... |
| `{codec}` | a kodek neve: `DDP`, `TrueHD Atmos`, ... |
| `{channels}` | `2.0`, `5.1`, `7.1`, ... |
| `{bitrate}` | a bitrate kbps-ben, TrueHD-nél üres |
| `{lang}`, `{title}` | a hangsáv címkéi |
| `{track}` | a `-ti` értéke |

Az üres értékek a szomszédos elválasztóval együtt kimaradnak. Példák a `Movie.thd` bemenetre (angol sáv), DDP 5.1 1024 kbps-re kódolva:
- `'{stem}'` (alapérték): `Movie`
- `'{stem}.{lang}'`: `Movie.eng`, és `Movie`, ha a sávnak nincs nyelvi címkéje
- `'{stem} [{codec} {channels}]'`: `Movie [DDP 5.1]`
- `'{stem}_{format}_{bitrate}'`: `Movie_ddp_1024`

Az ismeretlen helyettesítő hiba, az üres sablon `{stem}`. Felülbírálás egy futásra: `-ot` / `--output-template`, vagy egyetlen kimenet elnevezése `-on` / `--output-name`-mel (csak egy bemenettel).

### ddp_mode
`ddp_mode = 'standard'`

A 7.1 DDP profilja (az 5.1-et és az az alattiakat nem érinti).
- `'standard'` (alapérték): csak E-AC-3, 384-1792 kbps, dee_shim kell hozzá.
- `'bluray'`: AC-3 mag + E-AC-3, 768-1664 kbps, a csak AC-3-at ismerő eszközökön is lejátszható.

Felülbírálás egy futásra: `--ddp-mode`. A `deew -lb` kilistázza a pontos bitrate-eket.

### ddp_atmos_mode
`ddp_atmos_mode = 'streaming'`

A `ddp-atmos` profilja (truehdd vagy harletty, és dee_shim kell hozzá).
- `'streaming'` (alapérték): 5.1 Atmosszal, 384-1024 kbps, a streaming szolgáltatások formátuma, a legjobb eszköztámogatás.
- `'standard'`: 7.1 Atmosszal, csak E-AC-3, 768-2048 kbps.
- `'bluray'`: 7.1 Atmosszal, AC-3 mag + E-AC-3, 1152-1664 kbps.

Felülbírálás egy futásra: `--ddp-atmos-mode`.

### ac4_ims_mode
`ac4_ims_mode = 'general'`

Az `ac4-ims` profilja (immerzív sztereó fejhallgatóra és TV hangszórókra, 5.1 vagy Atmos forrásból).
- `'general'` (alapérték): a normál profil.
- `'music'`: nincs dialógus-erősítés, DRC `music_light`. A DEE music módja más DRC-t nem fogad el, ezért vele a `-r` csak `music_light` lehet.

Felülbírálás egy futásra: `--ac4-ims-mode`.

### surround_phase_shift
`surround_phase_shift = true`

A DEE 90°-os fáziseltolása a surround csatornákon, a Dolby surround kódolás része. DD-nél, DDP-nél és DDP Atmosnál működik. A `false` kikapcsolja. Alapérték: `true`. Felülbírálás egy futásra: `-sps on|off`.

### surround_3db_attenuation
`surround_3db_attenuation = false`

A surround csatornák 3 dB-es csillapítása. DD-nél, DDP-nél és TrueHD-nél működik. A `true` bekapcsolja. TrueHD-nél a deew indulás előtt rákérdez, mert a kimenet már nem azonos a forrással (a `-np` kihagyja a kérdést). Alapérték: `false`. Felülbírálás egy futásra: `-s3a on|off`.

### low_pass_filter
`low_pass_filter = true`

A DEE 120 Hz-es aluláteresztő szűrője az LFE csatornán. DD-nél és DDP-nél működik. A `false` kikapcsolja. Alapérték: `true`. Felülbírálás egy futásra: `-lpf on|off`.

### truehdd_warp_mode
`truehdd_warp_mode = ''`

A warp mód (hogyan lesznek az objektumok hangszórókra hajtva) TrueHD Atmos (truehdd) és DTS:X / Auro-3D (harletty) forrásoknál. Csak akkor használja, ha a forrásnak nincs sajátja.
- `''` (alapérték): nem adja át, a forrás metaadata vagy a dekóder alapértéke dönt.
- `'normal'`, `'warping'`, `'prologiciix'`, `'loro'`: a dekódernek átadott warp mód.

Felülbírálás egy futásra: `-wm` / `--warp-mode`.

### truehdd_bed_conform
`truehdd_bed_conform = false`

A truehdd bed conformance-e olyan TrueHD Atmos forrásokhoz, amelyeknek a bed-je objektumként jön ki. A `true` bekapcsolja. A DTS:X és Auro-3D forrásokat (harletty) mindig conformolja, ezen ez a kulcs nem változtat. Alapérték: `false`. Felülbírálás egy futásra: `-bc on|off`.

### truehdd_fill_gaps
`truehdd_fill_gaps = true`

A TrueHD Atmos forrásokban hiányzó időt csenddel tölti ki, így a hang szinkronban marad a videóval: egy remux kihagyhat hangot egy seamless branch-nél, és a sérült frame-ek is kimaradhatnak. Egy helyen legfeljebb 75 ms-ot tölt ki, és a deew figyelmeztetést mutat, hogy mennyit. A `false` kikapcsolja: akkor hasznos, ha nem összetartozó streameket fűztek össze, mert ott egy illesztés véletlenül hézagnak látszhat. A DTS:X és Auro-3D forrásokat (harletty) ez nem érinti. Alapérték: `true`. Felülbírálás egy futásra: `-fg on|off`.

## [defaults.bitrates]
Az egyes formátumok és csatornakiosztások alapértelmezett bitrate-je (kbps), amikor nem adsz meg `-b`-t:

| kulcs | formátum |
|:--|:--|
| `dd_1_0`, `dd_2_0`, `dd_5_1` | DD |
| `ddp_1_0`, `ddp_2_0`, `ddp_5_1` | DDP |
| `ddp_7_1_standard`, `ddp_7_1_bluray` | 7.1 DDP, a [ddp_mode](#ddp_mode) szerint |
| `ddp_atmos_streaming`, `ddp_atmos_standard`, `ddp_atmos_bluray` | DDP Atmos, a [ddp_atmos_mode](#ddp_atmos_mode) szerint |
| `ac4_2_0`, `ac4_5_1`, `ac4_atmos` | AC4 és AC4 Atmos |
| `ac4_ims` | AC4 IMS |
| `aac_2_0` | AAC (mindig 2.0) |

Alapértékek: 128, 256, 640 a DD-hez; 128, 256, 1024 a DDP-hez; 1536 mindkét 7.1 profilhoz; 1024, 1536, 1536 az Atmos profilokhoz; 256, 448, 448 az AC4-hez; 256 az AC4 IMS-hez és az AAC-hoz. Az érvényes értékek a formátumtól és a profiltól függnek: futtasd a `deew -lb` / `deew --list-bitrates` parancsot. A DEE által el nem fogadott értéket a deew a feladat indulásakor jelzi. A TrueHD-nek nincs bitrate-je. Felülbírálás egy futásra: `-b` / `--bitrate`.

Ebben a táblában csak ez a 16 kulcs engedélyezett.

## [gui_web]
A deew-gui és a deew-web beállításai. A CLI ezt a részt figyelmen kívül hagyja, csak el kell fogadnia.

- `theme = 'system'`: a `'system'` az operációs rendszert követi, `'light'` vagy `'dark'` (deew-gui; a deew-web böngészőnként a sajátját őrzi).
- `scaling = '100%'`: a deew-gui ablak nagyítása, `'80%'`-tól `'150%'`-ig (a deew-web a böngésző nagyítását használja).
- `window_size = '1100x900'`: a deew-gui ablak mérete pixelben (szélesség x magasság), akkor mentődik, ha az ablak átméretezése után 2 másodpercig nem változott a mérete; a maximalizált ablak mérete nem mentődik (a deew-web figyelmen kívül hagyja).
- `use_system_font = false`: a `true` a rendszer betűtípusát használja a beépített IBM Plex Sans helyett.
- `title_bar = 'custom'`: a `'custom'` a deew-gui saját címsorát rajzolja, a `'native'` az operációs rendszerét használja (csak deew-gui, érvényesítéshez indítsd újra).
- `progress = 'cli'`: a `'cli'` a CLI terminálkimenetét mutatja, a `'native'` folyamatjelzőket, figyelmeztetéseket és felugró kérdéseket mutat az ablakban.
- `show_advanced_options = false`: a `true` megjeleníti azokat az opciókat, amelyeket csak a CLI teljes súgója (`-fh`) sorol fel, a deew-gui-ban és a deew-web-ben; a „Show advanced options” jelölőnégyzet menti.
- `minimum_output_height = 320`: a kimeneti terület (CLI kimenet, folyamat, segédprogramok) legkisebb magassága pixelben, kisebb ablaknál az oldal görgethető.

## [gui_web.web_users]
A deew-web (a GUI böngészős változata) bejelentkezései, felhasználónként egy `név = 'hash'` sor. Ha a tábla üres, nem kér bejelentkezést. A hash egy argon2 hash, soha nem a jelszó: ezzel készítsd

```
deew-web --hash-password
```

(megkérdezi a jelszót és kiírja a hash-t). Két felhasználó:

```toml
[gui_web.web_users]
    alice = '$argon2id$v=19$m=19456,t=2,p=1$...'
    bob = '$argon2id$v=19$m=19456,t=2,p=1$...'
```

A szóközt vagy pontot tartalmazó nevet idézőjelbe kell tenni: `'jane doe' = '...'`. A deew-gui és a CLI ezt a táblát figyelmen kívül hagyja.
