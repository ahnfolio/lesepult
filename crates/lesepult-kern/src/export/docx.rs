//! Export als Word-Datei (`.docx`), von Hand als WordprocessingML geschrieben.
//!
//! Teile des Pakets: `[Content_Types].xml`, `_rels/.rels`, `word/document.xml`,
//! `word/_rels/document.xml.rels`, `word/styles.xml`, `word/settings.xml` und
//! `word/footnotes.xml`. Die Fußnoten haben die Trennnotizen mit den Nummern -1
//! (`separator`) und 0 (`continuationSeparator`) wie bei Word; die eigenen beginnen bei 1
//! und laufen über alle Seiten durch. Die Schrift „IBM Plex Sans“ steht nur als Name,
//! sie ist nicht eingebettet.

use super::{ExportOptionen, Exportformat, SeitenBlock, Stil, Stueck, dokument_bauen};
use crate::seite::Seite;
use std::io::{self, Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// Word-Dokument.
pub struct Docx;

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
                  xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
const KOPF: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const SCHRIFT: &str = "IBM Plex Sans";
/// Farbe `ROT` der App für rote Auszeichnung, `GEDAEMPFT` für Bleistift.
const ROT: &str = "A54A3E";
const GRAU: &str = "5A6561";

/// Maskiert Text für XML 1.0: `& < > " '`; Steuerzeichen (außer Tab, der vorher
/// abgetrennt wird) und die Nichtzeichen U+FFFE/U+FFFF entfallen, Zeilenenden werden
/// Leerzeichen.
pub(super) fn maskieren(s: &str) -> String {
    let mut aus = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => aus.push_str("&amp;"),
            '<' => aus.push_str("&lt;"),
            '>' => aus.push_str("&gt;"),
            '"' => aus.push_str("&quot;"),
            '\'' => aus.push_str("&apos;"),
            '\n' | '\r' => aus.push(' '),
            '\u{FFFE}' | '\u{FFFF}' => {}
            c if (c as u32) < 0x20 => {}
            c => aus.push(c),
        }
    }
    aus
}

fn lauf_eigenschaften(st: Stil) -> String {
    let mut p =
        format!("<w:rFonts w:ascii=\"{SCHRIFT}\" w:hAnsi=\"{SCHRIFT}\" w:cs=\"{SCHRIFT}\"/>");
    if st.kursiv {
        p.push_str("<w:i/>");
    }
    if st.gestrichen {
        p.push_str("<w:strike/>");
    }
    if st.rot {
        p.push_str(&format!("<w:color w:val=\"{ROT}\"/>"));
    } else if st.blei {
        p.push_str(&format!("<w:color w:val=\"{GRAU}\"/>"));
    }
    if st.doppelt {
        p.push_str("<w:u w:val=\"double\"/>");
    } else if st.unterstrichen {
        p.push_str("<w:u w:val=\"single\"/>");
    }
    if st.umrahmt {
        p.push_str("<w:bdr w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>");
    }
    if st.darueber {
        p.push_str("<w:vertAlign w:val=\"superscript\"/>");
    } else if st.darunter {
        p.push_str("<w:vertAlign w:val=\"subscript\"/>");
    }
    if st.kreis {
        p.push_str("<w:em w:val=\"circle\"/>");
    }
    format!("<w:rPr>{p}</w:rPr>")
}

/// Läufe für einen Text; Tabulatoren werden `<w:tab/>`.
fn laeufe(text: &str, st: Stil, aus: &mut String) {
    for (i, teil) in text.split('\t').enumerate() {
        if i > 0 {
            aus.push_str(&format!("<w:r>{}<w:tab/></w:r>", lauf_eigenschaften(st)));
        }
        let t = maskieren(teil);
        let t: String = t
            .chars()
            .filter(|c| !matches!(c, '\u{7f}'..='\u{9f}') || *c == '\u{85}')
            .collect();
        if t.is_empty() {
            continue;
        }
        let bewahren = t.starts_with(' ') || t.ends_with(' ');
        aus.push_str(&format!(
            "<w:r>{}<w:t{}>{t}</w:t></w:r>",
            lauf_eigenschaften(st),
            if bewahren {
                " xml:space=\"preserve\""
            } else {
                ""
            }
        ));
    }
}

fn absatz(
    stuecke: &[Stueck],
    stil: Option<&str>,
    umbruch: bool,
    fussnoten_ab: usize,
    aus: &mut String,
) {
    aus.push_str("<w:p>");
    if stil.is_some() || umbruch {
        aus.push_str("<w:pPr>");
        if let Some(s) = stil {
            aus.push_str(&format!("<w:pStyle w:val=\"{s}\"/>"));
        }
        if umbruch {
            aus.push_str("<w:pageBreakBefore/>");
        }
        aus.push_str("</w:pPr>");
    }
    for s in stuecke {
        match s {
            Stueck::Text(t, st) => laeufe(t, *st, aus),
            Stueck::Tab => aus.push_str("<w:r><w:tab/></w:r>"),
            Stueck::Fussnote(n) => aus.push_str(&format!(
                "<w:r><w:rPr><w:rStyle w:val=\"FootnoteReference\"/></w:rPr>\
                 <w:footnoteReference w:id=\"{}\"/></w:r>",
                fussnoten_ab + n
            )),
        }
    }
    aus.push_str("</w:p>");
}

fn dokument_xml(bloecke: &[SeitenBlock]) -> String {
    let mut d = format!("{KOPF}<w:document {NS}><w:body>");
    let mut fussnoten_ab = 0;
    for (i, b) in bloecke.iter().enumerate() {
        // Seitenumbruch vor dem ersten Absatz jeder Seite außer der ersten.
        let mut umbruch = i > 0;
        let erster = |u: &mut bool| std::mem::take(u);
        for (k, stil) in [
            (&b.ueberschrift, "Heading1"),
            (&b.foto, "Seitenkopf"),
            (&b.quelle, "Seitenkopf"),
        ] {
            if let Some(k) = k {
                absatz(
                    &[Stueck::Text(k.clone(), Stil::default())],
                    Some(stil),
                    erster(&mut umbruch),
                    fussnoten_ab,
                    &mut d,
                );
            }
        }
        for a in &b.absaetze {
            absatz(a, None, erster(&mut umbruch), fussnoten_ab, &mut d);
        }
        if umbruch {
            // Seite ohne jeden Inhalt: leerer Absatz trägt den Umbruch.
            absatz(&[], None, true, fussnoten_ab, &mut d);
        }
        fussnoten_ab += b.fussnoten.len();
    }
    d.push_str(
        "<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/>\
         <w:pgMar w:top=\"1417\" w:right=\"1417\" w:bottom=\"1417\" w:left=\"1417\" \
         w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>",
    );
    d
}

fn fussnoten_xml(bloecke: &[SeitenBlock]) -> String {
    let mut x = format!(
        "{KOPF}<w:footnotes {NS}>\
         <w:footnote w:type=\"separator\" w:id=\"-1\"><w:p><w:pPr><w:spacing w:after=\"0\" \
         w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:r><w:separator/></w:r></w:p></w:footnote>\
         <w:footnote w:type=\"continuationSeparator\" w:id=\"0\"><w:p><w:pPr><w:spacing \
         w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:r><w:continuationSeparator/>\
         </w:r></w:p></w:footnote>"
    );
    let mut nr = 0;
    for b in bloecke {
        for f in &b.fussnoten {
            nr += 1;
            let mut lauf = String::new();
            laeufe(&format!(" {f}"), Stil::default(), &mut lauf);
            x.push_str(&format!(
                "<w:footnote w:id=\"{nr}\"><w:p><w:pPr><w:pStyle w:val=\"FootnoteText\"/></w:pPr>\
                 <w:r><w:rPr><w:rStyle w:val=\"FootnoteReference\"/></w:rPr><w:footnoteRef/></w:r>\
                 {lauf}</w:p></w:footnote>"
            ));
        }
    }
    x.push_str("</w:footnotes>");
    x
}

fn styles_xml() -> String {
    format!(
        "{KOPF}<w:styles {NS}><w:docDefaults><w:rPrDefault><w:rPr>\
         <w:rFonts w:ascii=\"{SCHRIFT}\" w:hAnsi=\"{SCHRIFT}\" w:cs=\"{SCHRIFT}\" w:eastAsia=\"{SCHRIFT}\"/>\
         <w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/><w:lang w:val=\"de-DE\"/></w:rPr></w:rPrDefault>\
         <w:pPrDefault><w:pPr><w:spacing w:after=\"0\" w:line=\"276\" w:lineRule=\"auto\"/></w:pPr>\
         </w:pPrDefault></w:docDefaults>\
         <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/>\
         <w:qFormat/></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/>\
         <w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/>\
         <w:pPr><w:keepNext/><w:spacing w:before=\"0\" w:after=\"40\"/></w:pPr>\
         <w:rPr><w:b/><w:sz w:val=\"28\"/><w:szCs w:val=\"28\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Seitenkopf\"><w:name w:val=\"Seitenkopf\"/>\
         <w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/>\
         <w:pPr><w:keepNext/><w:spacing w:after=\"160\"/></w:pPr>\
         <w:rPr><w:color w:val=\"{GRAU}\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"FootnoteText\"><w:name w:val=\"footnote text\"/>\
         <w:basedOn w:val=\"Normal\"/><w:rPr><w:sz w:val=\"18\"/><w:szCs w:val=\"18\"/></w:rPr></w:style>\
         <w:style w:type=\"character\" w:default=\"1\" w:styleId=\"DefaultParagraphFont\">\
         <w:name w:val=\"Default Paragraph Font\"/><w:uiPriority w:val=\"1\"/><w:semiHidden/></w:style>\
         <w:style w:type=\"character\" w:styleId=\"FootnoteReference\">\
         <w:name w:val=\"footnote reference\"/><w:basedOn w:val=\"DefaultParagraphFont\"/>\
         <w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr></w:style></w:styles>"
    )
}

const INHALTSTYPEN: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\
<Override PartName=\"/word/settings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml\"/>\
<Override PartName=\"/word/footnotes.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml\"/>\
</Types>";

const WURZEL_BEZIEHUNGEN: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
</Relationships>";

const DOKUMENT_BEZIEHUNGEN: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/>\
<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes\" Target=\"footnotes.xml\"/>\
</Relationships>";

fn einstellungen_xml() -> String {
    format!(
        "{KOPF}<w:settings {NS}><w:footnotePr><w:footnote w:id=\"-1\"/><w:footnote w:id=\"0\"/>\
         </w:footnotePr></w:settings>"
    )
}

impl Exportformat for Docx {
    fn name(&self) -> &'static str {
        "Word"
    }

    fn endung(&self) -> &'static str {
        "docx"
    }

    fn schreiben(
        &self,
        seiten: &[(String, &Seite)],
        o: &ExportOptionen,
        ziel: &mut dyn Write,
    ) -> io::Result<()> {
        let bloecke = dokument_bauen(seiten, o, true)?;
        let teile: [(&str, String); 7] = [
            ("[Content_Types].xml", INHALTSTYPEN.into()),
            ("_rels/.rels", WURZEL_BEZIEHUNGEN.into()),
            ("word/document.xml", dokument_xml(&bloecke)),
            ("word/_rels/document.xml.rels", DOKUMENT_BEZIEHUNGEN.into()),
            ("word/styles.xml", styles_xml()),
            ("word/settings.xml", einstellungen_xml()),
            ("word/footnotes.xml", fussnoten_xml(&bloecke)),
        ];
        // Zip braucht wahlfreien Zugriff: erst im Speicher bauen, dann ausgeben.
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let opt = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, inhalt) in &teile {
            zip.start_file(*name, opt).map_err(io::Error::other)?;
            zip.write_all(inhalt.as_bytes())?;
        }
        let bytes = zip.finish().map_err(io::Error::other)?.into_inner();
        ziel.write_all(&bytes)
    }
}
