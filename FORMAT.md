# Format der Abschriften (Schema 1)

Je Foto eine Datei `.json` im Abschriftordner. Lesepult hält sich an dieses Format und lässt Felder, die es nicht kennt, unverändert stehen. Einige Felder stammen aus dem ersten Projekt (Eugen Dickerts Auszüge aus Pfarrmatrikeln, 1928/29) und fehlen sonst meist. „Agenten“ sind Programme oder KI-Helfer, die Seiten bearbeiten. Zwei Ebenen:

1. **Zeilen** – die Abschrift. Jede Schreibzeile des Fotos ist genau eine Zeile, in derselben Reihenfolge, mit denselben Umbrüchen. Was in einer Zeile deutlich getrennt steht (Spalten, große Lücken), wird durch einen Tabulator `\t` getrennt.
2. **Einträge** – die Auswertung. Ein Eintrag (Taufe, Tod, Trauung, …) verweist auf seine Zeilen und hat gegliederte Felder.

Lageangaben sind Bruchteile (0–1) der **Arbeitskopie** (aufrecht): `x` von links, `y` von oben. Sie sind grob (±0,01) und dienen nur zum Anspringen und zum späteren Sammeln unsicherer Stellen.

Eine Seite ohne Foto (etwa eine übernommene Abschrift) nennt weder `bild` noch `foto` noch `arbeitskopie`: Lesepult zeigt dann nur den Text. Ohne `felder` und ohne `y` stehen die Zeilen untereinander, und neue Zeilen bekommen kein `y`. Nennt die Seite ein Foto, das fehlt, wird das gemeldet.

`fundort` (optional, auf Seiten mit und ohne Foto): woher die Vorlage ist, `{"archiv": "…", "signatur": "…", "link": "https://…"}`, jeder Schlüssel für sich optional. `link` ist eine Webadresse (`http`/`https`), unter der das Bild im Browser zu sehen ist; Lesepult ruft sie nie selbst ab. Nicht zu verwechseln mit `quelle` (womit die Seite entstanden ist).

`drehung` (0, 90, 180, 270): Drehung im Uhrzeigersinn, mit der die Arbeitskopie aus dem (EXIF-aufrechten) Original gebaut ist. Lesepult kann sie ändern („Foto drehen“ im Werkzeug „Felder“): dann drehen alle Lagen der Seite mit (Felder, Zuschnitt, Zeilen, `tabstopps` bei 180°, Rahmen und Stellen), und die Arbeitskopie wird aus dem Original neu gebaut. Welche Drehung jede lokale Kopie hat, steht in `<arbeit>/_bilder/drehung.json` (`{"<Pfad unter _bilder>": {"drehung": 180, "stand": "<Bytes>:<Änderungszeit in ns>"}}`, je Rechner, nicht synchronisiert); passt eine Kopie nicht zur `drehung` ihrer Seite (oder ist sie seitdem verändert), baut Lesepult sie neu (`bilder::arbeitskopie_ausrichten`). Ist nichts gemerkt und das Original nicht erreichbar, wird die vorhandene Kopie ungeprüft gezeigt (nichts wird gemerkt), aber keine Lage daraus gewonnen: Die Lesepult warnt und sperrt solange alles, was Lagen aus dem Foto schreibt, und die Werkzeuge messen nicht. Vom Original abgeleitete Daten mit eigenen Kästen (`_voll/`, `zeichen_eigen.json` `quelle.kasten`/`belege`) drehen nicht mit.

```json
{
  "schema": 1,
  "bild": "SAM_1234.JPG",
  "ordner": "X_Matrikel",
  "unterordner": null,
  "band": "X",
  "arbeitskopie": "_bilder/X/SAM_1234.jpg",
  "drehung": 0,
  "seitentyp": "B",
  "seite_kopf": "Sterbefälle Januar bis März",
  "zeilen": [
    {"n": 1, "y": 0.130, "text": "__1878.__"},
    {"n": 4, "y": 0.212, "text": "[?unehel.] ⟨Kind⟩ ⟨der⟩ [^ledig.^] Anna Muster\t_12_\t3. Jan.",
     "unsicher": [
       {"stelle": "[?unehel.]", "x": 0.08, "lesarten": ["unehel."], "zeichen": "kreismarke", "grund": "Schleife mit Querstrich, nicht Kreis"}
     ]}
  ],
  "eintraege": [
    {"nr": 1, "art": "Tod", "zeilen": [4], "datum": "1878-01-03", "hausnummer": "12",
     "personen": [{"rolle": "verstorben", "bezeichnung": "Kind"}, {"rolle": "Mutter", "vorname": "Anna", "name": "Muster", "stand": "ledig"}],
     "alter": null, "ursache": null, "bemerkung": null}
  ],
  "summen": [{"bezug": "1878-01", "art": "Monat", "zeile": 2, "angegeben": 7, "gezaehlt": 7}],
  "fragen": ["…"],
  "geprueft": false
}
```

## Zeilen

- `y`: Mitte der Zeile (Höhe der Grundlinie etwa), ±0,01. Darf fehlen: Eine Zeile ohne `y` (und ohne `x0`/`x1`/`grundlinie`) ist „ohne Lage“ – sie hat Text, aber keinen Ort im Foto (z. B. nach „Löschen“ einer Zeile mit Text im Werkzeug „Felder“ von Lesepult). Werkzeuge überspringen solche Zeilen beim Ausschneiden, nie den Text.
- `text`: zeilengetreu, Auszeichnung siehe unten; Spalten mit `\t`.
- `unsicher` (nur wenn nötig): je unsichere Stelle ein Objekt, **in der Reihenfolge, in der sie im Text stehen**:
  - `stelle`: genau die Zeichenfolge im Text, z. B. `[?Kasp.]`, `[?⟨Ehefrau⟩]` oder `[?]`.
  - `x`: ungefährer Anfang der Stelle (±0,02).
  - `lesarten`: mögliche Lesungen, wahrscheinlichste zuerst (`[]` bei `[?]`, wenn keine Idee).
  - `zeichen`: Glossar-`id` (siehe `glossar.json`), wenn die Stelle ein bekanntes oder vermutetes Zeichen ist; sonst `null`. Damit lassen sich später alle Vorkommen eines Zeichens zusammen ansehen und gemeinsam auflösen.
  - `grund`: höchstens etwa 12 Wörter.
  - `kurzschrift` (bei jeder Kurzschriftstelle): die vermutete Zerlegung in Gabelsberger-Zeichen, damit die Prüfer das Foto mit den Mustern vergleichen können:
    `{"zeichen": ["k-k", "v-i", "vb-nd"], "erklaerung": "k-Bogen, i durch Hochstellung, nd-Schleife → Kind"}`.
    `zeichen` sind ids einer Zeichentafel (Konsonanten `k-…`, Vokale `v-…`, Verbindungen `vb-…`, Sigel `s-…`, Monate `m-…`, Vor-/Nachsilben `vs-…`/`ns-…`, Kürzungen `r-…`); ein nicht bestimmbarer Teil als `"?:Beschreibung"` (z. B. `"?:Schleife unten"`). Die Lesarten in `lesarten` folgen aus dieser Zerlegung.
  - `falsch` (optional, `true`): vom Prüfer als falsch gelesen markiert; `bisher` = die alte Lesung.
  - `kasten` (optional): `[x0, y0, x1, y1]` – das Zeichen genau eingerahmt (vom Prüfer mit ⇧+Ziehen).
  - `pruefer` (optional, `true`): auch der Prüfer ist sich hier unsicher. `maschine: false`: die Stelle hat nur der Prüfer als unsicher markiert (die Abschrift war sich sicher). Ohne diese Felder ist nur die Maschine unsicher. Agenten setzen beide Felder nie und lassen sie stehen.
  - `ki_vorschlag` (optional): `{name, grund}`, ein in der Hausgeschichte nachgeschlagener Name. Schreibt nur das Werkzeug `name_vorschlagen`; die Stelle bleibt unsicher, bis ein Mensch in „Prüfen“ entscheidet.
- `aufgeloest` (optional): Belege aufgelöster Stellen `{stelle, lesung, x, zeichen, kasten?, von, namenshilfe?}` – bleiben stehen, damit bestätigte Beispiele eines Zeichens später gezeigt und zum Lernen gesammelt werden können. `namenshilfe: true`: Der Name wurde mit Hilfe der Hausgeschichte gelesen; er ist dann nie Beleg für etwas anderes.
- `kurzschrift_rahmen` (optional): Rahmen um die Kurzschrift-Wortbilder der Zeile für den Kurzschrift-Datensatz: `[{"nr": 0, "stelle": "⟨Kind⟩", "kasten": [x0, y0, x1, y1], "quelle": "auto"|"pruefer"}]`. `nr` zählt die Kurzschriftstellen der Zeile in Textreihenfolge (unsichere Kurzschriftstellen `[?…]` und jedes `⟨…⟩` außerhalb davon). `auto` ist ein Vorschlag, `pruefer` ist in der App geprüft oder neu gezogen. Optional `umriss`: freie Form als Punktliste `[[x, y], …]` (in der App „Umriss“ nachgefahren), wenn ein Rechteck Nachbarschrift mitnehmen oder Striche abschneiden würde; `kasten` ist dann das umschließende Rechteck. Auch unsichere Kurzschriftstellen können `umriss` neben `kasten` haben. Agenten lassen das Feld unverändert.
- `fremdlesungen` (optional): maschinelle Lesungen der ganzen Zeile aus anderen Programmen, z. B. `[{"quelle": "Transkribus", "text": "…", "datum": "2026-11-28"}]`. Nur Hinweis für die Prüfer, nie Grundlage einer sicheren Lesung. Stammt die Lesung aus einem Sammelbild, steht `"sammelbild": "sammel-00x"` dabei; sie gilt dann nur für den ausgeschnittenen Teil der Zeile. Agenten lassen das Feld unverändert.
- `spalten` (optional): Anfang jedes Tab-Teils der Zeile (Bruchteile der Breite, `null` wo unbekannt), aus dem Foto gemessen. Die App setzt die Teile dorthin – so stehen auch Zeilen ohne Berufsangabe in ihrer Tabellenspalte. Ohne `spalten` gelten die `tabstopps` der Seite.
- `x0`, `x1` (optional): Lage der Zeile (linker und rechter Rand der Schrift, Bruchteile der Breite). Eine Zeile muss nicht über die ganze Breite gehen: Spalten oder Blöcke nebeneinander sind eigene Zeilen mit eigener Lage, in Lesereihenfolge. Gesetzt von der Zeilenerkennung und den Werkzeugen für Zeilen. Agenten lassen die Felder unverändert.
- `grundlinie` (optional): Grundlinie der Zeile im Foto als Punktliste `[[x, y], …]`; die App zeichnet die gewählte Zeile danach als Kurve und hebt/senkt die Textteile entlang einer gebogenen Zeile.
- `notiz` (optional): Bemerkung zur Zeile.
- `id` (optional): stabile Kennung der Zeile (`z-` + 8 Hex-Zeichen, z. B. `z-3fa9c1d2`), vergeben von Lesepult beim Speichern; bleibt beim Einfügen und Löschen anderer Zeilen und beim Neunummerieren von `n` gleich. Eindeutig je Seite. Agenten und Werkzeuge lassen das Feld unverändert und bauen Zeilen nie neu auf, sondern ändern Felder; neue Zeilen ohne `id` sind erlaubt.
- `feld` (optional): `id` des Feldes (siehe „Felder“), zu dem die Zeile gehört. Agenten und Werkzeuge lassen es unverändert.

## Felder

Eine Seite kann in **Felder** gegliedert sein: Blöcke mit Lage im Foto (Spalten, Kopf, Randnotiz …), in Lesereihenfolge. Jede Zeile gehört zu genau einem Feld.

- `felder` (optional, Seitenfeld): Liste in Lesereihenfolge, `[{"id": "f-3fa9c1d2", "kasten": [x0, y0, x1, y1]}, …]`, `kasten` in Bruchteilen von Breite und Höhe des Fotos. `id`: `f-` + 8 Hex-Zeichen, eindeutig je Seite, von Lesepult vergeben (spätestens beim Speichern). Weitere Schlüssel dürfen später dazukommen (z. B. `art`, `umriss`); Werkzeuge erhalten Unbekanntes.
- Die Zeilen in `zeilen` stehen in **Lesereihenfolge**: die Felder nacheinander, im Feld von oben nach unten.
- **Ohne `felder`** (oder mit leerer Liste) ist die ganze Seite ein Feld, wie bisher; bei einer Doppelseite (Zeilen mit `seite_teil`) jede Hälfte eins.
- **Zeile ohne `feld`** (z. B. von einem anderen Programm eingefügt): gehört zum Feld der vorangehenden Zeile, sonst zum ersten Feld. Verweist `feld` auf ein fehlendes Feld, gilt dasselbe. Nie ein Fehler, nie Datenverlust.
- Die Lage der Zeile steht weiter in der Zeile (`y`, `x0`, `x1`, `grundlinie`, `spalten`); die Schräge einer Zeile kommt aus `grundlinie` (Anfangs- und Endpunkt).
- Agenten und Werkzeuge lassen `felder` und `feld` unverändert (wie `id`, `x0`/`x1`).

## Freie Projekte (Seiten aus „Neues Projekt“)

Seiten anderer Projekte haben dasselbe Format; die Dickert-Felder (`band`, `eintraege`, `summen` …) fehlen meist. „Neues Projekt“ legt je Foto eine Seite `<Unterordner>/<Fotoname>.json` an, mit den erkannten Zeilen und leerem Text:

```json
{
  "bild": "DSC04746.JPG",
  "foto": "Leumundsbuch/DSC04746.JPG",
  "arbeitskopie": "_bilder/Leumundsbuch/DSC04746.jpg",
  "zeilen": [
    {"n": 1, "y": 0.1312, "x0": 0.08, "x1": 0.46, "seite_teil": "links", "text": ""},
    {"n": 2, "y": 0.1288, "x0": 0.54, "x1": 0.93, "seite_teil": "rechts", "text": ""}
  ],
  "doppelseite": true,
  "bund": 0.5012,
  "status": "offen"
}
```

- `foto`: Pfad des Originalfotos relativ zum Fotoordner des Projekts (`/` als Trenner). Daraus legt die App eine fehlende oder nicht zur `drehung` passende Arbeitskopie neu an.
- `arbeitskopie`: relativ zum lokalen Arbeitsordner des Projekts: `_bilder/<Unterordner>/<Fotoname>.jpg`, aufrecht, höchstens 1800 px.
- `doppelseite` (nur wenn `true`): das Foto zeigt zwei Buchseiten. Die Zeilen der linken Seite kommen zuerst (oben→unten), dann die der rechten; `n` zählt fortlaufend über beide.
- `bund` (nur bei `doppelseite`): Lage der Buchmitte (Falz) als Bruchteil der Breite.
- `seite_teil` (Zeile, nur bei Doppelseiten): `links` oder `rechts` – auf welcher Buchseite die Zeile steht. Die App legt die Markierung der gewählten Zeile nur über diese Hälfte (bis bzw. ab `bund`).
- `x0`, `x1` (Zeile): linker und rechter Rand der erkannten Schriftzeile als Bruchteile der Breite.
- `quelle`: `"odt"`, wenn der Text der Seite aus einer vorhandenen Abschrift (.odt) übernommen wurde; `seite_kopf` ist dann der Titel aus deren Kopfzeile. Agenten lassen das Feld unverändert.

## Stand der Seite

- `status` (optional): `offen` | `bearbeitung` | `geprueft` – setzt die Prüf-App; `geprueft: true` bleibt wie bisher gesetzt, wenn geprüft. `bearbeitet`: Datum der letzten Änderung in der App (JJJJ-MM-TT). Agenten und Skripte lassen beides unverändert; Seiten, die eine KI über Lesepult (MCP) ändert, stehen danach auf `bearbeitung`.

## Einträge

- `art`: `Taufe`, `Tod`, `Trauung`, `Konfirmation`, `Jahrtag`, `Statistik`, `Notiz`, `Buchbeschreibung`.
- `datum`: ISO, so weit bekannt (`1878-01`, `1878`).
- `personen[]`: `rolle` (verstorben, Täufling, Vater, Mutter, Ehemann, Ehefrau, Bräutigam, Braut, Vater des Bräutigams, Mutter der Braut, …, Zeuge, Pate, Patin, Taufender), `bezeichnung` (Kind, Witwe, …), `vorname`, `name`, `beruf`, `stand`, `herkunft`, `geboren`. Namen **so wie geschrieben** (Abkürzungen wie „Gg.“ bleiben). Unsichere Lesungen auch hier als `[?…]`, Auflösungen ohne `⟨⟩`.
- `hausnummer`: Text wie geschrieben, ohne Auszeichnung („386⅓“).
- `alter`, `ursache`, `bemerkung`: Text oder `null`.
- `id` (optional): stabile Kennung des Eintrags (`e-` + 8 Hex-Zeichen), sonst wie bei den Zeilen: von Lesepult beim Speichern vergeben, eindeutig je Seite, von Agenten und Werkzeugen unverändert gelassen; neue Einträge ohne `id` sind erlaubt.
- `personen[].id` (optional): `p-` + 8 Hex-Zeichen, vergeben wie die `id` des Eintrags, unverändert lassen. `personen[].folge` (optional): Verhältnis zur Person davor, `"gemeinsam"` oder `"danach"` (etwa zwei Besitzer nacheinander).
- `werte` (optional, am Eintrag, an der Person und an Listenzeilen): eigene Felder des Projekts, `{"<Schlüssel>": "Text"}`, Schlüssel `f-…` aus `_eintraege/arten.json`. Leere fehlen.
- `listen` (optional, am Eintrag): `{"<Schlüssel>": [{"id": "l-…", "werte": {…}}]}`, etwa die Gebäude eines Hauses; Schlüssel `l-…` aus `_eintraege/arten.json`.
- `von_ki` (optional, am Eintrag, an der Person und an Listenzeilen): Schlüssel der Felder, die eine KI ausgefüllt und noch kein Mensch bestätigt oder geändert hat, z. B. `["vorname", "beruf"]`.
- `ki` (optional, am Eintrag): `{"programm": "Claude"}`, wenn eine KI darin geschrieben hat; `programm` ist `null`, wenn es nicht bekannt ist. Bleibt nach dem Bestätigen stehen. Geprüft ist der Eintrag, wenn nirgends darin mehr `von_ki` steht.

**Eigene Eintragsarten:** `_eintraege/arten.json` im Abschriftordner, `{"schema": 1, "arten": [{"schluessel", "name", "aufbereiten", "rollen": [{"schluessel", "name", "bedeutet", "wohnt"}], "felder": [{"schluessel", "name", "form", "wo", "bedeutet"}], "listen": [{"schluessel", "name"}]}]}`. Fehlt die Datei, gelten die mitgelieferten Arten. Die Seiten nennen Schlüssel, nie Namen; umbenennen lässt sich deshalb alles. `form`: `text`, `zahl`, `betrag`, `datum`. `wo`: `eintrag`, `person` oder der Schlüssel einer Liste. `ausgeblendet: true` steht nicht mehr zur Wahl, vorhandene Angaben bleiben. Unbekanntes bleibt erhalten; Agenten ändern die Datei nicht.

## Seite

- `seitentyp`: frei, z. B. `A`–`F` oder `Deckel`.
- `summen`: angegebene Zahlen und die gezählten Einträge dazu; `art`: `Monat`, `Monat Kinder`, `Jahr`, `Jahr Kinder`, …
- `fragen`: Fragen an den Nutzer, die nur diese Seite betreffen.
- `tabstopps` (optional): Spaltenanfänge als Bruchteile der Breite, z. B. `[0.42, 0.62]`; der n-te Tabulator einer Zeile springt in der App an den n-ten Anfang (mehr Tabulatoren → letzter). Ändern: Alt + Klick ins Foto.

## Auszeichnung im Text

| Schreibung | Bedeutung |
|---|---|
| `⟨des⟩` | aus Kurzschrift aufgelöst |
| `[?Ökonom]` | unsichere Lesung (Eintrag in `unsicher`) |
| `[?]` | nicht gelesen (Eintrag in `unsicher`) |
| `⟨?⟩` | Kurzschrift-Wortbild, absichtlich nicht gelesen (je Wortbild eins; kein Eintrag in `unsicher`). Die Prüfer tragen die Lesung in der App ein → `⟨Kind⟩` mit Beleg in `aufgeloest`. |
| `_49_` / `__1878.__` | einfach / doppelt unterstrichen |
| `(○325)`, `(○)` | eingekreist; `(○)` allein = Kreismarke |
| `[-…-]` | durchgestrichen |
| `[4→5]` | überschrieben (alt→neu) |
| `[-Kasp.-][^J.^]` | getilgt und darüber ersetzt |
| `[^ledig.^]` | über der Zeile eingefügt, an der Stelle, auf die es sich bezieht |
| `[v…v]` | unter der Zeile eingefügt (Zusatz, der zu dieser Zeile gehört) |
| `[□8. ⟨Kd⟩]` | umrahmt |
| `{rot:…}`, `{blei:…}` | rote Farbe, Bleistift |
| `}` allein in einer Spalte | gezeichnete Sammelklammer |

Sonst: Rechtschreibung, Abkürzungen und Zeichensetzung wie im Original; `×`, `+`, `oo` bleiben Zeichen.

Geschrieben wird JSON mit kurzen Listen in einer Zeile (höchstens 110 Zeichen), siehe `crates/lesepult-kern/src/format.rs`.

## Nachschlagewerk

Stichwörter, Schreibweisen und Bedeutungen auf drei Ebenen.

Ablage, je Ebene eine Wurzel:
- **Alle Projekte:** Einstellung `nachschlagewerk`, sonst `<Nextcloud>/Ahnenforschung/Nachschlagewerk` (nur wenn der Ordner existiert).
- **Dieses Projekt:** `<daten>/_nachschlagen/`.
- **Ein Schreiber:** `<daten>/_nachschlagen/schreiber/<schreiber-id>/`.

`_nachschlagen` beginnt mit `_`, ist also nie eine Seite.

**Eine Datei je Eintrag:** `<wurzel>/eintraege/<id>.json`, formatiert wie Seiten (Breite 110). Zwei Rechner können gleichzeitig verschiedene Einträge anlegen, ohne sich zu stören. Gespeichert wird mit `stand`-Prüfung wie bei Seiten; ein neuer Eintrag darf eine vorhandene Datei nicht ersetzen. Die vorige Fassung geht nach `<wurzel>/_sicherung/eintraege/<id>.<JJJJMMTT-HHMMSS>.json` (innerhalb derselben Wurzel, nie überschrieben). Zwischendateien (`~` am Anfang) und Dateien ohne `.json` werden still übergangen. Konfliktkopien, kaputte und fremd benannte Dateien werden nicht geladen und als Fehler gemeldet; die übrigen Einträge bleiben nutzbar. Bekannte Felder mit falschem Typ (zum Beispiel `"schreibweisen": "dto"`) werden unverändert zurückgeschrieben, solange sie niemand ändert.

Ids von Schreibern und Einträgen werden zu Datei- und Ordnernamen und müssen aus ASCII-Buchstaben, Ziffern, `-` und `_` bestehen und dürfen kein Windows-Gerätename sein (`CON`, `PRN`, `AUX`, `NUL`, `COM0`–`COM9`, `LPT0`–`LPT9`).

Felder (in dieser Reihenfolge, danach unbekannte Felder unverändert in ihrer Reihenfolge):

```json
{"id": "n-1a2b3c4d", "stichwort": "〃", "schreibweisen": ["dto", "dito"], "art": "abkuerzung",
 "bedeutung": "dasselbe", "notiz": "", "belege": [{"seite": "VI/SAM_9001.json", "zeile": 3}],
 "bild": {"kennzeichen": {"seite": "VI/SAM_9001.json", "zeile": 3, "nr": 0}},
 "geloescht": false, "geaendert": "2026-12-02", "von": "Anna"}
```

- `id`: `n-` und 8 Hex-Zeichen, gleich dem Dateinamen.
- `art`: `ausdruck`, `abkuerzung`, `zeichen`, `wortbild` oder frei.
- `belege`: Kennzeichen von Fundstellen (frei, die App setzt `seite`, `zeile`, `nr`).
- `bild` (optional, fehlt sonst): `{"kennzeichen": …}` oder `{"datei": "bilder/n-….png"}`.

**Löschen ist nur eine Markierung:** `"geloescht": true`. Die Datei wird nie gelöscht, damit der andere Rechner den Eintrag nicht wiederbelebt. Gelöschte Einträge findet das Nachschlagen nie.

**Nachschlagen:** das Wort wird ohne Auszeichnung (`[?dto]` = `dto`), ohne Groß-/Kleinschreibung und in Unicode-NFC mit `stichwort` und `schreibweisen` verglichen. Reihenfolge der Treffer: Schreiber, Projekt, Alle.

**Schreiber-Zuordnung:** `<daten>/_nachschlagen/schreiber.json`:
`[{"id": "anna", "name": "Anna", "seiten": [{"ordner": "VI", "von": "SAM_9001", "bis": "SAM_9005"}]}]`.
Ein Bereich umfasst die Seiten des Ordners von … bis … (Dateiname ohne `.json`, beide Enden eingeschlossen; fehlende Angabe = offen). Das optionale Seitenfeld `schreiber` (Liste von ids) geht vor und gilt statt der Bereiche.

**Adapter (nur lesen, Dateien bleiben unverändert):** `glossar.json` erscheint als Einträge der Projekt-Ebene mit `art: "zeichen"`. Von einem Menschen gelesene Kurzschrift-Wortbilder (`⟨Lesung⟩` mit passendem Rahmen in `kurzschrift_rahmen`, und der Rahmen hat `quelle: "pruefer"` oder `aufgeloest` hat einen Beleg `von: "Prüfer"` mit dieser Lesung) erscheinen als Einträge der Schreiber-Ebene mit `art: "wortbild"`, ein Beleg je Vorkommen. Ein ungelesenes `⟨?⟩` wird nie ein Eintrag; Lesungen schlägt die Software nie vor.

## Merkzettel

Was beim Abschreiben auffällt, nie Teil der Abschrift: `<daten>/_merkzettel/eintraege/<id>.json`, eine Datei je Zettel. `_merkzettel` beginnt mit `_`, ist also nie eine Seite.

```json
{"id": "m-1a2b3c4d", "text": "Schreibt „Jänner“ statt „Januar“",
 "ort": {"seite": "VI/SAM_9001.json", "zeile": "z-3fa9c1d2", "n": 4, "wort": "Jänner", "ab": 8},
 "von": "", "vorher": "…", "erledigt": true, "geloescht": true,
 "angelegt": "2026-12-29", "geaendert": "2026-12-29"}
```

- `ort`: ohne `seite` gilt der Zettel für das ganze Projekt, ohne `n` für die ganze Seite. `zeile` ist die `id` der Zeile, `n` ihre Nummer beim Schreiben (gilt nur, solange die Zeile keine `id` hat). `wort` und `ab` (Stelle im Text ohne Auszeichnung, in Zeichen) nennen ein Wort der Zeile.
- `von`: `"KI"` oder leer (ein Mensch).
- `vorher` (optional): Text des Menschen, bevor die KI ihn ergänzt hat; fehlt, sobald der Mensch entschieden hat. Der Text des Menschen muss im ergänzten Text unverändert vorkommen.
- `erledigt`, `geloescht` (optional): setzt nur ein Mensch. Gelöscht ist nur eine Markierung, die Datei bleibt.

`notiz` (Zeile) und `fragen` (Seite) aus früheren Fassungen erscheinen ebenfalls als Merkzettel und bleiben in der Seite stehen. Ihre Kennung (`m-s…`) entsteht aus Seite und Text; wird so ein Zettel geändert oder erledigt, gilt die Datei mit dieser Kennung an seiner Stelle.

## Aufbereitung

Antworten aus dem Bereich „Aufbereiten“ (Zusatz `eintraege`), unter `<daten>/_aufbereitung/`; die Abschrift bleibt davon unberührt. `_aufbereitung` beginnt mit `_`, ist also nie eine Seite.

- `seiten/<Ordner>/<Seite>.json`: Antworten zu den Einträgen einer Seite.
- `vorschlaege/<Ordner>/<Seite>.json`: Vorschläge der KI zu offenen Fragen dieser Seite.
- `abkuerzungen_ki.json`: was die KI zu Abkürzungen sagt, projektweit. `abkuerzungen` ist eine Liste aus `kurz`, `wert`, `grund`, `sicher` (gilt, bis ein Mensch es prüft; fehlt es, zählt die Antwort erst nach der Prüfung) und `programm`.
- `regeln.json`: Projektweites. Fehlt ein Feld, gilt die Vorgabe der App.
- `kennungen.json`: dauerhafte Kennungen für die Übergabe an die Hausgeschichte.
- `uebergabe.json`: `nummer` und `pruefsumme` der letzten Übergabe.
- `_sicherung/…`: vorige Fassungen.

```json
{"antworten": [{"eintrag": "e-51b0c2d9", "person": [0, "Vater"], "feld": "vorname", "wert": "Johann",
  "art": "bestaetigt", "geschrieben": "Joh."}]}
```

- `person`: Platz in `personen[]` und Rolle; fehlt sie, gilt die Antwort dem Eintrag.
- `feld`: `vorname`, `name`, `beruf`, `hausnummer`, `zaehlung`, `datum`, `aufnahme`, `wohnt` (`ja`/`nein`, `geschrieben` ist die Rolle), `gebaeude` (bei eigenen Eintragsarten; `person` ist dann `[ab 10000, "<Feld>@<id der Listenzeile>"]`, es zählt nur der Name). `art`: `bestaetigt`, `ueberschrieben`, `abgelehnt`.
- `geschrieben`: was beim Antworten dastand. Steht dort inzwischen anderes, gilt die Antwort nicht mehr.
- `vorschlaege_abgelehnt` (optional, neben `antworten`): abgelehnte Vorschläge der KI als `{eintrag, person, feld, wert}`. Dieselben kommen nicht wieder.
- `namenshilfe` (optional): `true`, wenn der Name mit Hilfe der Hausgeschichte gelesen wurde.

Vorschläge der KI sind keine Antworten: `{"vorschlaege": [{"eintrag", "person", "feld", "wert", "grund", "geschrieben"}]}`, Felder wie oben, höchstens einer je Stelle. Steht dort inzwischen anderes als `geschrieben`, verfällt er.

`regeln.json`: `abkuerzungen` (Abkürzung eines Vornamens → Bedeutungen; mehrere: noch offen), `abkuerzungen_beruf` (dasselbe für Berufe), `abkuerzungen_gebaeude` (dasselbe für Gebäude, nur wenn es welche gibt), `abkuerzungen_text` (dasselbe für alles andere in der Abschrift; gilt auch in Einträgen, wo es für das Feld nichts Eigenes gibt; steht eine Abkürzung für sich selbst, ist sie keine), `abkuerzungen_ki_nein` (Abkürzung → Bedeutungen der KI, die ein Mensch abgelehnt hat), `familiennamen` (geschrieben → gemeint), `berufe_gleich`, `zaehlungen` (`name`, `von`, `bis`), `gleich_bis`, `abstand_jahre`, `zaehlung_je_gruppe`, `gruppen`, `vorauswahl`.

`vorauswahl` stammt aus der Ansicht „Personen“, die es bis 0.8 gab. Neuere Fassungen lesen es nicht und lassen es stehen.

`gruppen` hält fest, wer dieselbe Person ist. Eine Nennung ist `{"eintrag": {"rel", "id"}, "platz", "rolle", "geschrieben"}`; steht im Eintrag inzwischen ein anderer Name als in `geschrieben`, gilt die Antwort für sie nicht mehr.

- `{"zusammen": {"wer": [Nennung …], "vorname", "name"}}`: eine Person, gesucht unter diesem Namen (beide freiwillig). Die geschriebenen Formen bleiben.
- `{"getrennt": [[Nennung …], [Nennung …]]}`: je Liste eine andere Person.
- `{"zugeordnet": {"wer": […], "person": {"id", "name", "kennung", "projekt"}}}` und `{"nicht_zugeordnet": …}`: ist die Person der Hausgeschichte oder ausdrücklich nicht. `kennung` (der Person) und `projekt` (der Projektdatei) gibt es ab Schema 6 der Hausgeschichte; dann gilt die Antwort, solange die Kennung dort zu genau einer Person mit ähnlichem Namen führt, auch nach dem Zusammenführen. Ohne Kennung müssen `id` und Name noch zusammenpassen. Sonst wird neu gefragt.

`kennungen.json` entsteht mit der ersten Übergabe: `{"herkunft", "seiten": {Seite: {id des Eintrags: {"kennung", "nennungen": [{"kennung", "id" (der Person, falls sie eine hat; dann zählt nur sie), "rolle", "geschrieben", "zustand"}], "listenzeilen": {id der Zeile: Kennung}}}}}`. Kennungen sind 32 Hex-Zeichen und ändern sich nie; an Rolle und geschriebenem Namen wird eine Nennung wiedererkannt. `zustand` fehlt im Normalfall; sonst `ungeklaert` (nicht sicher wiedergefunden), `fraglich` (könnte die ungeklärte sein) oder `weg` (steht nicht mehr im Eintrag, die Kennung bleibt reserviert). Die Übergabedatei selbst ist für das Programm Hausgeschichte bestimmt und hier nicht beschrieben.

Gespeichert wird mit `stand`-Prüfung wie bei Seiten; gibt es die Datei schon, ohne dass sie geladen wurde, ist das ein Konflikt. Unbekannte zusätzliche Felder bleiben erhalten. Versteht die App eine Antwort nicht, meldet sie die Datei als Fehler und überschreibt sie nicht.

## Projektdatei `<Titel>.lesepult`

Ein ganzes Projekt zum Weitergeben, ein ZIP-Archiv:

- `lesepult.json`: `format` (1), `titel`, `ordner` (Name des Abschriftordners), `seiten`, `fotos` und `fotos_fehlen` (Anzahl). Wird zuletzt geschrieben; ohne sie ist die Datei unvollständig.
- `Abschrift/…`: der Abschriftordner, immer mit `projekt.json`. Ohne versteckte Dateien, Zwischendateien (`~…`), Arbeitskopien und Sicherungen.
- `Fotos/…`: die Originalfotos der Seiten unter ihrem Pfad relativ zum Fotoordner (nur auf Wunsch).
