# Lesepult

Fotos handschriftlicher Vorlagen Zeile für Zeile abschreiben und prüfen: Kirchenbücher, Protokolle, Briefe, Tagebücher. Links das Foto, rechts die Abschrift, jede Zeile an ihrem Platz. Für Mac, Windows und Linux.

Lesepult gehört zusammen mit [Hausgeschichte](https://github.com/ahnfolio/hausgeschichte): Mit Lesepult schreibst du die Quelle ab, mit Hausgeschichte führst du die Angaben Haus für Haus zusammen. Jedes Programm lässt sich auch allein benutzen. Mehr dazu auf der [Webseite](https://ahnfolio.github.io/lesepult/).

*Lesepult is a desktop app for transcribing photos of handwritten documents line by line, with the photo and the transcription side by side. The interface is available in German and English.*

![Foto und Abschrift nebeneinander](bilder/spiegelseite.png)

Lesepult ist noch eine Vorschau. Die Bilder hier zeigen erfundene Seiten.

## Was es kann

- **Neues Projekt aus einem Fotoordner:** Je Foto (JPG, PNG) entsteht eine Seite, die Schriftzeilen erkennt Lesepult im Foto.
- **Abschreiben neben dem Foto:** Foto und Text laufen gemeinsam mit. Spalten, Randnotizen und Doppelseiten bleiben, wo sie sind.
- **Unsichere Stellen:** mit möglichen Lesarten merken und später der Reihe nach klären, auf Wunsch gleich auf allen Seiten.
- **Suchen und Ersetzen** über alle Seiten, dazu ein **Nachschlagewerk** für Abkürzungen und alte Ausdrücke.
- **Diktieren:** Das Gesprochene wird auf dem eigenen Rechner erkannt. Der Ton wird nicht gespeichert und verlässt den Rechner nicht.
- **Weitergeben:** als Text, Word oder ODT, oder das ganze Projekt als eine Datei.
- **Aufbereiten:** Abkürzungen einmal für das ganze Projekt auflösen. Die Abschrift bleibt dabei unverändert.
- **Eintragen** (Zusatz `eintraege`, bei neuen Projekten an, sonst unter Einstellungen › Projekt): aus der fertigen Abschrift Einträge machen, fehlende Angaben klären und alles an das Programm Hausgeschichte übergeben.
- **Eigene Eintragsarten:** Welche Arten, Rollen und Felder es gibt, legt jedes Projekt selbst fest, etwa für ein Brandkataster mit einer Liste der Gebäude.
- **KI-Hilfe, wenn man möchte:** Über eine Schnittstelle (MCP) kann eine KI Seiten entziffern und eintragen. Das ist optional und von Haus aus nicht verbunden.

![Eine unsichere Stelle prüfen](bilder/pruefen.png)

## Installieren

Die fertigen Dateien stehen unter [Releases](../../releases):

| Rechner | Datei |
| --- | --- |
| **Mac** (ab macOS 11) | `Lesepult-macos.dmg` |
| **Windows** 10 oder 11 (64 Bit) | `Lesepult-Setup.exe` |
| **Linux** (64 Bit, Intel/AMD) | `Lesepult-x86_64.AppImage` |

Lesepult ist nicht bei Apple oder Microsoft angemeldet. Deshalb warnen Mac und Windows beim ersten Start. Was dann zu klicken ist, steht Schritt für Schritt in den [Hinweisen zum Release](packaging/release-hinweise.md).

**Neue Fassungen** meldet Lesepult ab 0.3.0 selbst und baut sie auf Klick ein. Dafür fragt es beim Start, höchstens einmal am Tag, bei GitHub nach und schickt nichts über dich oder deine Projekte mit. Abschalten: Einstellungen › Allgemein.

## Erste Schritte

1. Start › **Neues Projekt …**, Fotoordner, Name und Ablage wählen.
2. Eine Seite öffnen und abschreiben. Gespeichert wird von selbst, die vorige Fassung liegt jeweils in `_sicherung/`.
3. Alle Tastenkürzel: Hilfe › Tastenkürzel.

**Zu zweit arbeiten:** denselben Projektordner auf beiden Rechnern öffnen, etwa über eine Nextcloud. Nur nicht zugleich an derselben Seite: Wurde sie anderswo geändert, fragt Lesepult nach und überschreibt nichts.

**Diktat:** In „Abschreiben“ auf das Mikrofon klicken oder **F2** drücken, in jedem Projekt. Beim ersten Mal lädt Lesepult auf Nachfrage ein Sprachmodell (490 MB): Parakeet TDT 0.6B v3 von NVIDIA, Lizenz CC BY 4.0. Alte Schreibweisen und seltene Namen versteht es oft falsch, also immer gegenlesen.

## KI anbinden (optional)

Lesepult lässt sich ganz ohne KI-Programm nutzen, dann bleiben Fotos und Texte auf dem eigenen Rechner. Wer möchte, verbindet ein KI-Programm, das MCP unterstützt (zum Beispiel Claude Desktop). In dessen Konfiguration eintragen und es neu starten:

```json
{
  "mcpServers": {
    "lesepult": {
      "command": "/Applications/Lesepult.app/Contents/MacOS/lesepult",
      "args": ["--mcp"]
    }
  }
}
```

Unter Windows steht dort der Pfad zu `Lesepult.exe`, mit doppelten `\\`.

- Fotos und Texte, die sich die KI ansieht, gehen an deren Anbieter.
- Die KI kann zu neuen Fotos Seiten anlegen, Zeilen erkennen lassen, abschreiben und suchen. Prüfen muss ein Mensch.
- Vorhandenen Text soll die KI nur auf ausdrücklichen Wunsch ersetzen. Geprüfte Seiten sind gesperrt.
- Eine KI verliest sich: jede Seite gegenlesen.

## Selbst bauen

[Rust](https://rustup.rs) installieren, unter Linux dazu `libasound2-dev`, dann:

```sh
cargo run --release -p lesepult-app
cargo test --workspace
```

Beim ersten Bauen lädt `sherpa-onnx-sys` fertige Bibliotheken für die Spracherkennung von GitHub.

| Ordner | Inhalt |
| --- | --- |
| `crates/lesepult-app` | Oberfläche und MCP-Schnittstelle |
| `crates/lesepult-kern` | Seiten lesen und speichern, Zeilenerkennung, Export |
| `crates/lesepult-diktat` | Mikrofon und Spracherkennung |
| `crates/gestalt` | Farben, Schriften, Bedienelemente |
| `packaging` | Installationsdateien für Mac, Windows und Linux |

Wie die Abschriften gespeichert werden, steht in [FORMAT.md](FORMAT.md). Kommentare im Quelltext nennen manchmal `pruefen.py`, `pruefen.html`, `docs/…` oder „Task“-Nummern. Sie meinen eine ältere, nicht veröffentlichte Fassung und deren Planung.

Entwickelt wird in einem eigenen Arbeitsbereich, hier erscheinen die fertigen Fassungen. Fehler und Wünsche gern unter „Issues“.

## Lizenz

Copyright © 2026 Joberndo

Lesepult ist freie Software unter der [GNU General Public License, Version 3](LICENSE) (nur diese Version). Es kommt ohne jede Gewährleistung. Fremde Bausteine und ihre Lizenzen: [packaging/FREMDLIZENZEN.txt](packaging/FREMDLIZENZEN.txt), Schriften: [OFL.txt](crates/gestalt/assets/fonts/OFL.txt).

Entstanden mit Hilfe von KI.
