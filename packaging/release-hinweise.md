Lesepult: Fotos handschriftlicher Vorlagen zeilengetreu abschreiben und prüfen, Desktop-App (Vorschau).

## Welche Datei brauche ich?

| Rechner | Datei |
| --- | --- |
| **Mac** (alle, ab macOS 11) | `Lesepult-macos.dmg` |
| **Windows** 10 oder 11 (64 Bit) | `Lesepult-Setup.exe` |
| **Linux** (64 Bit, Intel/AMD) | `Lesepult-x86_64.AppImage` |

Die Dateien stehen unten unter „Assets“. Entpacken muss man nichts.

*English: Lesepult is available in English and German. Download the file for your computer under “Assets” below. Step-by-step help in English: [ahnfolio.github.io](https://ahnfolio.github.io/en/lesepult/).*

Lesepult ist nicht bei Apple oder Microsoft angemeldet. Deshalb warnen Mac und Windows **beim ersten Start**. Das ist hier in Ordnung, wenn die Datei von dieser Seite stammt; danach startet Lesepult ohne Nachfrage. Nach einer neuen Fassung kann die Warnung noch einmal kommen.

### Mac

1. `Lesepult-macos.dmg` doppelklicken. Im Fenster das Symbol **Lesepult** auf **Programme** ziehen.
2. Im Ordner „Programme“ **Lesepult** doppelklicken. Es kommt eine Meldung, dass Lesepult nicht geöffnet wurde. Auf **Fertig** klicken (nicht „In den Papierkorb legen“).
3. **Apfel-Menü › Systemeinstellungen … › Datenschutz & Sicherheit** öffnen und ganz nach unten rollen. Neben dem Hinweis auf Lesepult **Dennoch öffnen** klicken, noch einmal **Dennoch öffnen** bestätigen und das Mac-Passwort eingeben.

Bis macOS 14 geht es kürzer: mit der rechten Maustaste auf Lesepult klicken, **Öffnen** wählen und noch einmal **Öffnen** klicken.

### Windows

1. `Lesepult-Setup.exe` herunterladen und doppelklicken. Will der Browser die Datei nicht behalten: bei der Meldung auf **…** klicken, dann **Beibehalten** und **Trotzdem beibehalten**.
2. Erscheint „Der Computer wurde durch Windows geschützt“: auf **Weitere Informationen** klicken, dann auf **Trotzdem ausführen**. Fehlt dieser Knopf und nennt Windows 11 die „Intelligente App-Steuerung“ (Smart App Control), lässt Windows Programme ohne Anmeldung bei Microsoft gar nicht zu. Dann bitte nichts umstellen, sondern unter „Issues“ melden.
3. Den Schritten folgen. Ein Administrator-Passwort ist nicht nötig. Danach steht **Lesepult** im Startmenü.

Entfernen: unter Windows 11 **Einstellungen › Apps › Installierte Apps**, unter Windows 10 **Einstellungen › Apps › Apps & Features**; dort bei Lesepult **Deinstallieren** wählen (vorher Lesepult schließen). Einstellungen und Abschriften bleiben erhalten.

### Linux

1. Mit der rechten Maustaste auf `Lesepult-x86_64.AppImage` klicken, **Eigenschaften** wählen und **Als Programm ausführbar** einschalten (je nach Schreibtisch unter „Zugriffsrechte“). Im Terminal: `chmod +x Lesepult-x86_64.AppImage`.
2. Die Datei doppelklicken.

Passiert dabei nichts, fehlen meist zwei Bausteine des Systems. Unter Ubuntu, Debian und Linux Mint im Terminal: `sudo apt install fuse3 libxkbcommon-x11-0`. Andere Systeme nennen sie ähnlich (`fuse3`, `libxkbcommon-x11`). Neue Fassungen und das Sprachmodell lädt Lesepult mit `curl`; fehlt es: `sudo apt install curl`. Nötig ist außerdem eine Grafikumgebung.

### Neue Fassung

Ab 0.3.0 meldet sich Lesepult selbst: Gibt es eine neue Fassung, erscheint oben rechts **Neue Fassung**. Ein Klick darauf und auf **Jetzt aktualisieren** genügt. Ungefragt wird nichts eingebaut. Nachgesehen wird beim Start, höchstens einmal am Tag, bei GitHub; dabei wird nichts über dich oder deine Projekte verschickt. Abschalten: Einstellungen › Allgemein. Der Mac fragt danach vielleicht noch einmal, ob Lesepult das Mikrofon benutzen darf.

Von Hand, auch von einer älteren Fassung aus: Lesepult schließen und die neue Datei genauso öffnen; sie ersetzt die alte Fassung (auf dem Mac beim Ziehen **Ersetzen** wählen). Einstellungen und Abschriften bleiben erhalten.

## Neu in 0.9.0

**Ein klarer Ablauf in vier Schritten:** Abschreiben, Prüfen, Aufbereiten, Eintragen. Du wählst sie oben links.

- **Abschreiben und Prüfen** zeigen nur noch Foto und Text, ohne Felder für Einträge.
- **Aufbereiten** löst Abkürzungen auf, jetzt in der ganzen Abschrift und auch, bevor es Einträge gibt. Übliche wie „u.“ und „Nr.“ kennt Lesepult selbst; bei mehrdeutigen wie „S.“ fragt es. Die Abschrift bleibt, wie sie ist.
- **Eintragen** ist neu: Daneben steht immer die Abschrift, das Foto lässt sich unten in der Leiste ausblenden. „Fehlende Angaben“ und „An die Hausgeschichte übergeben“ sind hierher gezogen. Vorhandene Einträge bleiben erhalten. In Projekten ohne Einträge fehlt dieser Schritt.
- **Personen** gibt es hier nicht mehr: Welche Einträge dieselbe Person nennen, klärst du in der Hausgeschichte (ab 0.8.0). Deine bisherigen Antworten bleiben erhalten und gehen bei der Übergabe mit.

**Wenn du ein KI-Programm verbunden hast:**

- Was die KI sicher weiß, gilt sofort und ist als „KI, ungeprüft“ gekennzeichnet. Unsicheres zählt erst, wenn du es geprüft hast.
- In „Prüfen“ zeigt **Von der KI** alles auf einmal, Unsicheres zuerst: bestätigen, ändern oder ablehnen.
- Die KI kann Abkürzungen auflösen und auch auf geprüften Seiten Einträge anlegen. Den Text geprüfter Seiten ändert sie nie.
- Antworten, die eine KI früher nur vorgeschlagen hat, bleiben Vorschläge.
- Die Kennzeichnung geht bei der Übergabe mit. Hausgeschichte 0.8.0 liest die Datei, zeigt die Kennzeichnung aber noch nicht an.

Ein KI-Programm, das schon verbunden ist, vor dem Aktualisieren beenden und danach neu starten.

## Neu in 0.8.0

- **Beispiel öffnen:** Auf der Startseite gibt es ein fertiges Übungsprojekt: das erfundene Dorf Haselbronn mit neun Seiten. Einiges ist schon abgeschrieben, einiges wartet auf dich, die Lösungen liegen dabei. Du arbeitest in einer eigenen Kopie und kannst nichts kaputt machen.
- **Merkzettel:** Fällt dir beim Abschreiben etwas auf, hältst du es rechts unter „Merkzettel“ fest, zu einem Wort, einer Zeile, einer Seite oder dem ganzen Projekt. In die Abschrift, den Export und die Übergabe an die Hausgeschichte kommt davon nichts. Bisherige Notizen erscheinen dort auch; was sonst unter „Notiz“ stand, heißt jetzt „Zeile“.
- **Foto, Text und Reiter frei anordnen:** Am Griff mit den sechs Punkten lässt sich jeder Bereich an eine andere Stelle ziehen oder als eigenes Fenster herausziehen, etwa auf einen zweiten Bildschirm. Unter Linux mit Wayland geht das Herausziehen über das Menü am Griff. Auf zwei Bildschirmen mit verschiedener Vergrößerung ist es noch nicht erprobt; klemmt etwas, bitte unter „Issues“ melden.
- **Ein verbundenes KI-Programm kann mehr:** Merkzettel lesen und schreiben, Seiten ohne Foto anlegen, die Quelle einer Seite festhalten und das Beispiel öffnen.
- **„Aufbereiten“** zeigt jetzt auch die Fotos von Seiten, die noch nie geöffnet waren.

**Hausgeschichte:** Einträge mit eigenen Arten, etwa aus einem Brandkataster, liest sie ab 0.8.0 ein. Das Beispiel enthält solche Einträge.

Ein KI-Programm, das schon verbunden ist, vor dem Aktualisieren beenden und danach neu starten.

## Neu in 0.7.1

- **Diktat behoben:** Beim ersten Laden des Sprachmodells kam „Die geladene Datei ist beschädigt“. Der Anbieter hatte die Datei ausgetauscht. Lesepult lädt das Modell jetzt von einer eigenen, festen Stelle. Wer es schon hat, muss nichts neu laden. In 0.7.0 und älter lässt es sich nicht mehr laden.
- **Diktat in jedem Projekt:** Das Mikrofon in „Abschreiben“ gibt es jetzt überall, ohne es vorher einzuschalten.
- **Seiten ohne Foto anlegen:** Ein Projekt lässt sich auch ohne Fotos anfangen, etwa für eine Quelle, die nur online steht. Woher die Seite stammt, hältst du als Quelle fest, auch mit Link; der Export nimmt sie mit. Ein Foto lässt sich später ergänzen. Den Link öffnet nur dein Browser, Lesepult ruft ihn nie selbst ab.

## Neu in 0.7.0

- **Eigene Eintragsarten:** Welche Einträge es gibt und welche Felder, Rollen und Listen sie haben, legst du je Projekt selbst fest: **Bearbeiten › Eintragsarten …**. Vorlagen gibt es unter anderem für Brandkataster und Bürgerbuch. „Aufbereiten“ richtet sich danach.
- **Einträge ein- und ausschalten:** Bei neuen Projekten sind sie an, sonst unter **Einstellungen › Projekt**.
- **Einträge schneller ausfüllen:** Text markieren und mit der rechten Maustaste oder Strg+K (Mac: Cmd+K) **Übernehmen als** wählen. Der Reiter „Einträge“ zeigt nur noch, was ausgefüllt ist. Was ein KI-Programm einträgt, trägt das Zeichen „KI“, bis du es bestätigst oder änderst.
- **Seiten ohne Foto** zeigen nur den Text.
- **Rechte Spalte:** Die Reiter stehen in einer Zeile mit Symbolen, und die Spalte lässt sich am linken Rand breiter ziehen. „Nachschlagen“ steckt jetzt in der Suchzeile oben: Ein Klick ins leere Suchfeld zeigt, was das Nachschlagewerk zum Wort an der Schreibmarke weiß.
- **Englisch:** Die Oberfläche gibt es auch auf Englisch (Einstellungen › Allgemein). Beim ersten Start richtet sie sich nach der Sprache des Rechners. Noch nur deutsch: die gesprochenen Diktatbefehle und die Auskünfte an KI-Programme.
- **Hausgeschichte:** Lesepult liest auch Projektdateien, in die Angaben aus Lesepult übernommen wurden.

**Wichtig, wenn du an die Hausgeschichte übergibst:** Benutzt auch nur ein Eintrag eine eigene Art, kann die Hausgeschichte die ganze Übergabedatei erst ab 0.8.0 einlesen, davor also auch die Kirchenbücher desselben Projekts nicht. Nimm mit einer älteren Hausgeschichte für ein Brandkataster ein eigenes Lesepult-Projekt. Ohne eigene Arten bleibt alles, wie es ist.

**Reihenfolge:** Zuerst Lesepult aktualisieren, dann die Hausgeschichte. Lesepult 0.6.0 und älter können eine Projektdatei der Hausgeschichte nicht mehr lesen, sobald sie dort Einträge aus Lesepult enthält. Arbeitet ihr zu zweit an einem Projekt, bringt beide Rechner auf 0.7.0.

Ein KI-Programm, das schon verbunden ist, vor dem Aktualisieren beenden und danach neu starten.

## Neu in 0.6.0

- **Ein verbundenes KI-Programm kann mehr:** Zu neuen Fotos Seiten anlegen, das Foto drehen, Felder und Zeilen erkennen, abschreiben, Zeilen ordnen, Wörter im ganzen Projekt ersetzen (erst mit Vorschau) und im Nachschlagewerk nachsehen und ergänzen. Vorhandenen Text ändert es nur, wenn du es verlangst; geprüfte Seiten nie. Gegenlesen musst du weiterhin. Ohne KI-Programm ändert sich nichts.
- **Gänsefüßchen in „Aufbereiten“:** Steht in einer Zeile `"` oder „dito“, übernimmt „Aufbereiten“ die Angabe aus der Zeile darüber. Wo es nicht eindeutig ist, fragt es. Die Abschrift bleibt 1 zu 1.
- **Foto drehen:** Wer danach Felder und Zeilen neu erkennen lässt, bekommt auf einer noch leeren Seite keine doppelten Zeilen mehr.

Ein KI-Programm, das schon verbunden ist, vor dem Aktualisieren beenden und danach neu starten.

## Neu in 0.5.0

Alles Neue betrifft den Bereich „Aufbereiten“ (Projekte mit dem Zusatz `eintraege`). Statt „Einträge“ stehen dort jetzt zwei Ansichten:

- **Abkürzungen:** Eine Liste aller abgekürzten Vornamen und Berufe. Was eine Abkürzung heißt, legst du einmal fest; es gilt im ganzen Projekt und für alles, was später dazukommt. Einzelne Stellen können abweichen. Eigene Abkürzungen kommen mit „+ Abkürzung“ dazu. Die Abschrift bleibt, wie sie ist.
- **Fehlende Angaben:** Was die Hausgeschichte braucht, aber nicht in der Quelle steht, etwa eine Hausnummer. Daneben steht, worauf sich ein Vorschlag stützt, mit den Zeilen aus den Fotos.
- **Unsicher Gelesenes** steht nur noch in „Prüfen“.
- **Hausgeschichte mit KI-Einträgen:** Lesepult liest auch Projektdateien, in die dort eine KI eingetragen hat. Was noch niemand bestätigt hat, zählt nicht mit.

## Neu in 0.4.1

- **Gelbe Stellen:** Wer den Text einer unsicheren Stelle direkt ändert, hat sie gelesen. Beim Verlassen der Zeile gilt das als deine Lesung. Das kleine Fenster mit den Lesarten ist weg; ein Klick zeigt die Stelle rechts in der Spalte unter „Unsicher“.
- **Änderungen von anderswo erscheinen von selbst:** Was ein KI-Programm oder ein anderer Rechner im Projekt ändert, ist nach wenigen Sekunden zu sehen, ohne Lesepult neu zu öffnen.

## Neu in 0.4.0

**Der Bereich „Aufbereiten“** macht aus den Einträgen einer Abschrift (Taufen, Trauungen, Todesfälle) Angaben für das Programm Hausgeschichte. Er erscheint in Projekten mit dem Zusatz `eintraege`; alle anderen Projekte bleiben, wie sie sind.

- **Einträge:** Links steht, was geschrieben ist, daneben, was gemeint ist. Abkürzungen löst Lesepult auf, wo es eindeutig ist; sonst fragt es. Die Abschrift bleibt, wie sie ist.
- **Personen:** Lesepult schlägt vor, welche Einträge dieselbe Person nennen. Die Regeln dafür kannst du ändern und ergänzen. (Seit 0.9.0 in der Hausgeschichte.)
- **Übergabe:** Einmal die Projektdatei der Hausgeschichte wählen, dann schreibt Lesepult nach jeder Änderung eine Übergabedatei daneben. Einlesen muss sie die Hausgeschichte.
- **KI, wenn du möchtest:** Ein verbundenes KI-Programm kann Einträge anlegen und Antworten vorschlagen. Entscheiden musst du.

Wer 0.3.0 oder neuer hat, bekommt diese Fassung oben rechts angeboten.

## Zusammen arbeiten

Zwei Personen können über einen gemeinsamen Ordner (etwa in der Nextcloud) am selben Projekt arbeiten, aber **nicht zugleich an derselben Seite**: Wurde eine Seite anderswo geändert, speichert Lesepult nicht darüber, sondern fragt (Neue Fassung laden, Meine Fassung behalten, Später).

## Stand

Neues Projekt aus einem Fotoordner, Seitenübersicht, Zeilen und Felder aus dem Foto erkennen, Abschreiben neben dem Foto, unsichere Stellen prüfen, Suchen und Ersetzen, Nachschlagewerk, Export (Text, Word, ODT mit Textfeldern), Projekt als eine Datei weitergeben, Einträge für die Hausgeschichte aufbereiten, Diktat (braucht einmalig ein Sprachmodell von 490 MB, der Ton bleibt auf dem Rechner), auf Wunsch Verbindung zu einem KI-Programm (MCP, optional).

## Lizenz

GNU General Public License, Version 3. Die Lizenzen der fremden Bausteine liegen jeder Datei bei.
