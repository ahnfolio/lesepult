//! Foto und Abschrift gekoppelt: Zoom und Ausschnitt im Foto zeigen in der Liste
//! dieselben Zeilen, Scrollen der Liste verschiebt das Foto, die gewählte Zeile springt
//! im Foto. Abschaltbar (Werkzeug „Gekoppelt“, je Projekt gemerkt).
//!
//! In `pruefen.html` teilen Foto und Satz **eine** Ansicht (`transform()`, Zeile 810–813,
//! setzt beide). Hier steht neben dem Foto eine Zeilenliste; die Kopplung ist darum
//! reine Zustandslogik (ohne Widgets testbar):
//!
//! * **Foto → Liste** ([`Quelle::Foto`]): [`sichtbarer_bereich`] → [`sichtbare_zeilen`]
//!   (Zeilenmitte `y` bzw. Mitte der `grundlinie`, bei `seite_teil` nur die waagerecht
//!   sichtbare Hälfte bis bzw. ab `bund`, wie `markiere`, pruefen.html:788-789) →
//!   [`liste_ziel`] → `scroll_to` der Liste.
//! * **Liste → Foto** ([`Quelle::Liste`]): oberste Listenzeile → [`foto_aus_liste`].
//! * **Auswahl → Foto** ([`Quelle::Auswahl`]): [`foto_zu_zeile`] wie `zuZeile`
//!   (pruefen.html:828-833), auch entkoppelt (wie `waehle(i, true)`, pruefen.html:999).
//!   Gekoppelt folgt die Liste dem Sprung (R43, [`liste_ziel`] hält die Auswahl sichtbar).
//!
//! **Keine Rückkopplung.** Jede Änderung der Ansicht trägt ihre [`Quelle`]; nur der
//! Nutzer (Foto, Liste, Auswahl) löst die Gegenseite aus, nie [`Quelle::Kopplung`]:
//! * Das Foto folgt der Liste direkt in `update` (kein eigener Task); diese Änderung
//!   scrollt die Liste nie.
//! * Scrollt die App die Liste (`scroll_to`, über [`OffeneSeite::liste_scrollen`], auch
//!   `sichtbar_halten` und `nach_oben`), meldet iced erst beim nächsten Redraw ein
//!   `ListeGescrollt`. Bis dahin kann schon das nächste Ziel gesetzt sein (durchgehendes
//!   Zoomen). Darum stehen die ausstehenden Ziele in einer kurzen Warteschlange
//!   [`OffeneSeite::liste_erwartet`] (höchstens [`ERWARTET_MAX`], die ältesten fallen
//!   weg), Regel R42. [`echo_von`] sucht das älteste passende Ziel (gleicher Abstand bis
//!   [`TOLERANZ`], vom Ende der Liste begrenzt wie in iced): Das Ereignis ist dann
//!   [`Quelle::Kopplung`] und entfernt dieses Ziel und alle älteren. Ein Ereignis, das zu
//!   keinem passt, leert die Warteschlange: Kommt ein Echo nie (etwa weil iced bei
//!   unverändertem Abstand nichts meldet), bleibt nichts hängen; das nächste Scrollen
//!   des Nutzers wirkt. Ohne Änderung des Abstands (nur neue Größe: Fenster, Trenner) ist
//!   ein `ListeGescrollt` gar keine Bewegung.

use iced::mouse;
use iced::widget::canvas::{self, Event, Geometry};
use iced::{Point, Rectangle, Renderer, Size, Task, Theme, keyboard};
use lesepult_kern::seite::Seite;
use serde_json::Value;

use crate::abschrift::{KOPF_HOEHE, LISTE, LISTE_RAND, ZEILE_HOEHE, zeile_hoehe};
use crate::app::Message;
use crate::foto::{self, FotoAnsicht, rad_delta};
use crate::pruefen::OffeneSeite;

/// Woher eine Änderung der Ansicht kommt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quelle {
    /// Der Nutzer zoomt oder verschiebt das Foto (Mausrad, Ziehen, Lupe, Einpassen).
    Foto,
    /// Der Nutzer scrollt die Liste.
    Liste,
    /// Eine Zeile wird gewählt (Klick, ↑/↓, n/N).
    Auswahl,
    /// Die Kopplung selbst (Echo eines `scroll_to`): löst nichts weiter aus.
    Kopplung,
}

/// `zuZeile` (pruefen.html:832): Liegt die Zeile über 15 % …
pub const SPRUNG_OBEN: f32 = 0.15;
/// … oder unter 85 % der Feldhöhe …
pub const SPRUNG_UNTEN: f32 = 0.85;
/// … wird das Foto verschoben, bis sie bei 40 % steht.
pub const SPRUNG_ZIEL: f32 = 0.4;
/// Mitte der obersten Listenzeile im Foto, in Bildschirmpunkten von oben: auf derselben
/// Höhe wie in der Liste. Foto-Feld und Abschrift-Karte beginnen gleich hoch; in der
/// Karte liegen über der Liste der Kopf ([`KOPF_HOEHE`], geschätzt) und die Linie (1),
/// dann der Rand und die halbe Zeile. (In der Standardschrift; sonst [`foto_oben`].)
pub const FOTO_OBEN: f32 = KOPF_HOEHE + 1.0 + LISTE_RAND + ZEILE_HOEHE / 2.0;

/// [`FOTO_OBEN`] bei der Zeilenhöhe `zh` ([`zeile_hoehe`]).
pub fn foto_oben(zh: f32) -> f32 {
    KOPF_HOEHE + 1.0 + LISTE_RAND + zh / 2.0
}
/// Bis so viele Bildschirmpunkte gilt ein gemeldeter Abstand der Liste als gleich.
pub const TOLERANZ: f32 = 1.0;
/// Höchstens so viele ausstehende Ziele von `scroll_to` (R42).
pub const ERWARTET_MAX: usize = 8;

/// Leerer Bereich (x0 > x1, y0 > y1): Keine Zeile passt, auch keine bei 0.
const LEER: [f64; 4] = [
    f64::INFINITY,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NEG_INFINITY,
];

/// Sichtbarer Bereich des Bildes im Feld als Bruchteile `[x0, y0, x1, y1]` (kann über
/// 0–1 hinausgehen, wenn das Feld mehr als das Bild zeigt). Ohne Bild- oder Feldgröße
/// ein wirklich leerer Bereich (x0 > x1, y0 > y1), in dem keine Zeile liegt.
pub fn sichtbarer_bereich(a: &FotoAnsicht, feld: Size, bild: Size) -> [f64; 4] {
    if !(bild.width > 0.0 && bild.height > 0.0 && feld.width > 0.0 && feld.height > 0.0) {
        return LEER;
    }
    let lo = a.feld_zu_bild(Point::ORIGIN);
    let ru = a.feld_zu_bild(Point::new(feld.width, feld.height));
    let (w, h) = (f64::from(bild.width), f64::from(bild.height));
    [
        f64::from(lo.x) / w,
        f64::from(lo.y) / h,
        f64::from(ru.x) / w,
        f64::from(ru.y) / h,
    ]
}

/// Grundlinie einer Zeile (mindestens zwei Punkte `[x, y]`), sonst `None`.
fn grundlinie(z: &serde_json::Map<String, Value>) -> Option<Vec<[f64; 2]>> {
    let gl: Vec<[f64; 2]> = z
        .get("grundlinie")?
        .as_array()?
        .iter()
        .filter_map(|p| {
            let p = p.as_array()?;
            Some([p.first()?.as_f64()?, p.get(1)?.as_f64()?])
        })
        .collect();
    (gl.len() >= 2).then_some(gl)
}

/// Lage der Zeile `i` als Bruchteil der Höhe: mit `grundlinie` deren Höhe in der Mitte
/// (zwischen erstem und letztem Punkt), sonst `y`; ohne beides `None`
/// (auf einer Seite aus reinem Text ihr Platz auf dem Blatt).
pub fn zeilen_lage(s: &Seite, i: usize) -> Option<f64> {
    let z = s.zeile(i)?;
    if let Some(gl) = grundlinie(z) {
        let mitte = (gl[0][0] + gl[gl.len() - 1][0]) / 2.0;
        return Some(foto::gl_hoehe(&gl, mitte));
    }
    z.get("y")
        .and_then(Value::as_f64)
        .or_else(|| lesepult_kern::satz::text_lage(s, i))
}

/// Die Zeilen, deren Lage ([`zeilen_lage`]) in `[y0, y1]` liegt; mit `x0`/`x1` (Task
/// 25a) bzw. `seite_teil` nur, wenn ihr waagerechter Bereich ([`foto::zeilen_x`]: die
/// Lage, sonst die Hälfte links `[0, bund]`, rechts `[bund, 1]`, `bund` Standard 0,5) den
/// Bereich `[x0, x1]` überlappt (eine Berührung am Rand zählt nicht).
pub fn sichtbare_zeilen(s: &Seite, bereich: [f64; 4]) -> Vec<usize> {
    let [x0, y0, x1, y1] = bereich;
    (0..s.zeilen_anzahl())
        .filter(|&i| {
            let Some(y) = zeilen_lage(s, i) else {
                return false;
            };
            if !(y >= y0 && y <= y1) {
                return false;
            }
            // Task 25a: mit eigener Lage (`x0`/`x1`) oder `seite_teil` zählt, ob die Zeile
            // waagerecht im Ausschnitt liegt; ohne beides geht sie über die ganze Breite.
            let eigen = s.zeile(i).is_some_and(|z| {
                ["x0", "x1", "seite_teil"]
                    .iter()
                    .any(|k| z.get(*k).is_some_and(|v| !v.is_null()))
            });
            if !eigen {
                return true;
            }
            let (a, b) = foto::zeilen_x(s, i);
            a < x1 && b > x0
        })
        .collect()
}

/// Die Zeile, die oben in der Liste stehen soll: die erste sichtbare. Läge die gewählte
/// Zeile dann außerhalb der `zeilen_im_feld` Zeilen der Liste ([`zeilen_im_feld`] zieht
/// den Rand oben ab, die unterste ist also ganz zu sehen), so weit verschoben, dass
/// sie sichtbar bleibt (darüber: sie steht oben; darunter: sie steht unten). Nichts
/// sichtbar: `None` (die Liste bleibt).
pub fn liste_ziel(
    sichtbar: &[usize],
    auswahl: Option<usize>,
    zeilen_im_feld: usize,
) -> Option<usize> {
    let erste = *sichtbar.first()?;
    let n = zeilen_im_feld.max(1);
    Some(match auswahl {
        Some(a) if a < erste => a,
        Some(a) if a >= erste + n => a + 1 - n,
        _ => erste,
    })
}

/// `zuZeile(i)` (pruefen.html:828-833): Die Zeile bei `y` (Bruchteil) steht im Feld bei
/// `ym = y · H · s + ty`. Liegt sie über 15 % oder unter 85 % der Feldhöhe, wird
/// senkrecht verschoben, bis sie bei 40 % steht; sonst `None`. Maßstab und waagerechte
/// Lage bleiben.
pub fn foto_zu_zeile(a: &FotoAnsicht, feld: Size, bild: Size, y: f64) -> Option<FotoAnsicht> {
    let ym = (y * f64::from(bild.height)) as f32 * a.s + a.ty;
    let h = feld.height;
    if ym < h * SPRUNG_OBEN || ym > h * SPRUNG_UNTEN {
        Some(FotoAnsicht {
            ty: a.ty - (ym - h * SPRUNG_ZIEL),
            ..*a
        })
    } else {
        None
    }
}

/// Liste → Foto: senkrecht so verschieben, dass die oberste Listenzeile (Lage
/// `oberste_y`) im Foto oben steht, ihre Mitte [`FOTO_OBEN`] Punkte unter dem Rand wie
/// in der Liste. Maßstab und waagerechte Lage bleiben. (`feld` für die Gleichheit der
/// Schnittstelle mit den übrigen Rechnungen; oben hängt nicht von der Feldhöhe ab.)
pub fn foto_aus_liste(a: &FotoAnsicht, feld: Size, bild: Size, oberste_y: f64) -> FotoAnsicht {
    foto_aus_liste_bei(a, feld, bild, oberste_y, ZEILE_HOEHE)
}

/// [`foto_aus_liste`] bei der Zeilenhöhe `zh` der Liste ([`foto_oben`]).
pub fn foto_aus_liste_bei(
    a: &FotoAnsicht,
    _feld: Size,
    bild: Size,
    oberste_y: f64,
    zh: f32,
) -> FotoAnsicht {
    FotoAnsicht {
        ty: foto_oben(zh) - (oberste_y * f64::from(bild.height)) as f32 * a.s,
        ..*a
    }
}

/// Abstand der Liste von oben, bei dem Zeile `zeile` oben steht (ihr Rand
/// [`LISTE_RAND`] bleibt darüber sichtbar).
pub fn liste_oben_fuer(zeile: usize) -> f32 {
    liste_oben_fuer_bei(zeile, ZEILE_HOEHE)
}

/// [`liste_oben_fuer`] bei der Zeilenhöhe `zh`.
pub fn liste_oben_fuer_bei(zeile: usize, zh: f32) -> f32 {
    zeile as f32 * zh
}

/// Die oberste Zeile der Liste beim Abstand `oben`: die erste, von der mindestens die
/// Hälfte zu sehen ist.
pub fn oberste_zeile(oben: f32) -> usize {
    oberste_zeile_bei(oben, ZEILE_HOEHE)
}

/// [`oberste_zeile`] bei der Zeilenhöhe `zh`.
pub fn oberste_zeile_bei(oben: f32, zh: f32) -> usize {
    ((oben - LISTE_RAND - zh / 2.0) / zh).ceil().max(0.0) as usize
}

/// So viele ganze Zeilen passen in den Ausschnitt der Höhe `hoehe` (mindestens eine),
/// wenn eine Zeile oben steht ([`liste_oben_fuer`]): über ihr bleibt der Rand
/// [`LISTE_RAND`] sichtbar, also wird er abgezogen. So wird die unterste (etwa die
/// gewählte Zeile in [`liste_ziel`]) nie angeschnitten.
pub fn zeilen_im_feld(hoehe: f32) -> usize {
    zeilen_im_feld_bei(hoehe, ZEILE_HOEHE)
}

/// [`zeilen_im_feld`] bei der Zeilenhöhe `zh`.
pub fn zeilen_im_feld_bei(hoehe: f32, zh: f32) -> usize {
    (((hoehe - LISTE_RAND) / zh).floor().max(0.0) as usize).max(1)
}

/// Höhe des ganzen Inhalts der Liste mit `n` Zeilen.
pub fn liste_inhalt(n: usize) -> f32 {
    liste_inhalt_bei(n, ZEILE_HOEHE)
}

/// [`liste_inhalt`] bei der Zeilenhöhe `zh`.
pub fn liste_inhalt_bei(n: usize, zh: f32) -> f32 {
    2.0 * LISTE_RAND + n as f32 * zh
}

/// Was die Liste beim Scrollen meldet (aus `scrollable::Viewport`): Abstand von oben,
/// Höhe des Ausschnitts, Höhe des Inhalts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListenAusschnitt {
    pub oben: f32,
    pub hoehe: f32,
    pub inhalt: f32,
}

impl ListenAusschnitt {
    /// Aus dem `Viewport` der Liste.
    pub fn aus(v: iced::widget::scrollable::Viewport) -> ListenAusschnitt {
        ListenAusschnitt {
            oben: v.absolute_offset().y,
            hoehe: v.bounds().height,
            inhalt: v.content_bounds().height,
        }
    }
}

/// Das älteste ausstehende Ziel, dessen Echo `a` ist: Abstand gleich dem Ziel, begrenzt
/// auf das Ende der Liste wie in iced (`inhalt − hoehe`), bis [`TOLERANZ`].
pub fn echo_von(erwartet: &[f32], a: ListenAusschnitt) -> Option<usize> {
    let max = (a.inhalt - a.hoehe).max(0.0);
    erwartet
        .iter()
        .position(|z| (z.clamp(0.0, max) - a.oben).abs() <= TOLERANZ)
}

/// Woher ein gemeldetes `ListeGescrollt` kommt. `erwartet` sind die ausstehenden Ziele
/// der App (älteste zuerst), `alt_oben`/`alt_hoehe` der zuletzt bekannte Abstand und die
/// Höhe.
///
/// * Echo eines Ziels ([`echo_von`]) → [`Quelle::Kopplung`] (nichts weiter).
/// * Abstand unverändert, oder nur die Höhe des Ausschnitts geändert (Fenster, Trenner;
///   iced begrenzt dann selbst) → `None` (keine Bewegung).
/// * sonst → [`Quelle::Liste`] (der Nutzer scrollt).
pub fn liste_quelle(
    erwartet: &[f32],
    alt_oben: f32,
    alt_hoehe: Option<f32>,
    a: ListenAusschnitt,
) -> Option<Quelle> {
    if echo_von(erwartet, a).is_some() {
        return Some(Quelle::Kopplung);
    }
    let hoehe_neu = alt_hoehe.is_some_and(|h| (h - a.hoehe).abs() > TOLERANZ);
    if (a.oben - alt_oben).abs() <= TOLERANZ || hoehe_neu {
        return None;
    }
    Some(Quelle::Liste)
}

impl OffeneSeite {
    /// Höhe einer Zeile der Liste in ihrer Schriftgröße ([`OffeneSeite::schrift`]).
    pub fn zeile_hoehe(&self) -> f32 {
        zeile_hoehe(self.schrift)
    }

    /// Ansicht der Spiegelseite (Task 25g): gekoppelt dieselbe wie das Foto (gleicher
    /// Ausschnitt, gleicher Zoom), sonst ihre eigene.
    pub fn spiegel_sicht(&self, gekoppelt: bool) -> FotoAnsicht {
        if gekoppelt || self.ohne_foto() {
            self.ansicht
        } else {
            self.spiegel_ansicht
        }
    }

    /// Die Ansicht, die Zoomen und Verschieben auf der Spiegelseite ändern
    /// ([`OffeneSeite::spiegel_sicht`]): gekoppelt die des Fotos.
    pub fn spiegel_sicht_mut(&mut self, gekoppelt: bool) -> &mut FotoAnsicht {
        if gekoppelt || self.ohne_foto() {
            &mut self.ansicht
        } else {
            &mut self.spiegel_ansicht
        }
    }

    /// Merkt das Ziel eines `scroll_to` als ausstehend (R42); sind es mehr als
    /// [`ERWARTET_MAX`], fällt das älteste weg.
    pub fn erwarten(&mut self, ziel: f32) {
        self.liste_erwartet.push(ziel);
        if self.liste_erwartet.len() > ERWARTET_MAX {
            let zu_viel = self.liste_erwartet.len() - ERWARTET_MAX;
            self.liste_erwartet.drain(..zu_viel);
        }
    }

    /// Sichtbarer Bereich des Fotos ([`sichtbarer_bereich`]) mit der aktuellen Größe des
    /// Feldes (sie ändert sich mit dem Trenner); ohne Bild oder Feld `None`.
    pub fn sichtbarer_bereich(&self) -> Option<[f64; 4]> {
        let (feld, bild) = (self.feld?, self.bildgroesse()?);
        Some(sichtbarer_bereich(&self.ansicht, feld, bild))
    }

    /// Höhe des Ausschnitts der Liste: gemeldet, sonst aus dem Foto-Feld daneben (gleich
    /// hoch) ohne den Kopf.
    pub fn liste_ausschnitt_hoehe(&self) -> f32 {
        self.liste_hoehe
            .or(self.feld.map(|f| f.height - KOPF_HOEHE))
            .unwrap_or(0.0)
            .max(0.0)
    }

    /// Scrollt die Liste auf `oben` (auf das Ende begrenzt) und merkt das Ziel, damit
    /// das Echo (`ListeGescrollt`) als [`Quelle::Kopplung`] erkannt wird. Steht die Liste
    /// schon dort, geschieht nichts (iced meldete dann auch nichts).
    pub fn liste_scrollen(&mut self, oben: f32) -> Task<Message> {
        let hoehe = self.liste_ausschnitt_hoehe();
        let max = if hoehe > 0.0 {
            (liste_inhalt_bei(self.seite.zeilen_anzahl(), self.zeile_hoehe()) - hoehe).max(0.0)
        } else {
            f32::INFINITY
        };
        let oben = oben.clamp(0.0, max);
        if (oben - self.liste_oben).abs() <= TOLERANZ {
            return Task::none();
        }
        self.liste_oben = oben;
        self.erwarten(oben);
        iced::widget::operation::scroll_to(
            LISTE,
            iced::widget::operation::AbsoluteOffset {
                x: None,
                y: Some(oben),
            },
        )
    }

    /// Foto → Liste: Die Liste zeigt dieselben Zeilen wie das Foto ([`liste_ziel`]).
    pub fn liste_folgt_foto(&mut self) -> Task<Message> {
        let Some(bereich) = self.sichtbarer_bereich() else {
            return Task::none();
        };
        let sichtbar = sichtbare_zeilen(&self.seite, bereich);
        let zh = self.zeile_hoehe();
        let n = zeilen_im_feld_bei(self.liste_ausschnitt_hoehe(), zh);
        match liste_ziel(&sichtbar, self.auswahl, n) {
            Some(z) => self.liste_scrollen(liste_oben_fuer_bei(z, zh)),
            None => Task::none(),
        }
    }

    /// Liste → Foto: Das Foto zeigt oben die oberste Zeile der Liste (die erste mit Lage
    /// ab ihr); Maßstab bleibt.
    pub fn foto_folgt_liste(&mut self) {
        let (Some(feld), Some(bild)) = (self.feld, self.bildgroesse()) else {
            return;
        };
        let zh = self.zeile_hoehe();
        let oberste = oberste_zeile_bei(self.liste_oben, zh);
        let lage = (oberste..self.seite.zeilen_anzahl()).find_map(|i| zeilen_lage(&self.seite, i));
        if let Some(y) = lage {
            self.ansicht = foto_aus_liste_bei(&self.ansicht, feld, bild, y, zh);
        }
    }

    /// Auswahl → Foto: Die gewählte Zeile springt im Foto wie `zuZeile`, falls sie nicht
    /// zwischen 15 und 85 % der Höhe steht. Lage aus `y`, ohne `y` die Grundlinie.
    /// `true`, wenn das Foto gesprungen ist.
    pub fn zu_zeile(&mut self) -> bool {
        let (Some(i), Some(feld), Some(bild)) = (self.auswahl, self.feld, self.bildgroesse())
        else {
            return false;
        };
        let y = self
            .seite
            .zeile(i)
            .and_then(|z| z.get("y"))
            .and_then(Value::as_f64)
            .or_else(|| zeilen_lage(&self.seite, i));
        match y.and_then(|y| foto_zu_zeile(&self.ansicht, feld, bild, y)) {
            Some(neu) => {
                self.ansicht = neu;
                true
            }
            None => false,
        }
    }

    /// Ein `ListeGescrollt` kommt an (R42): Ist es das Echo eines ausstehenden Ziels,
    /// fallen dieses und alle älteren weg ([`Quelle::Kopplung`]); stehen noch jüngere
    /// aus, bleibt `liste_oben` beim jüngsten (die Liste ist auf dem Weg dorthin). Sonst
    /// wird die Warteschlange geleert und die Quelle bestimmt ([`liste_quelle`]).
    pub fn liste_gescrollt(&mut self, a: ListenAusschnitt) -> Option<Quelle> {
        let alt_hoehe = self.liste_hoehe.replace(a.hoehe);
        if let Some(i) = echo_von(&self.liste_erwartet, a) {
            self.liste_erwartet.drain(..=i);
            self.liste_oben = self.liste_erwartet.last().copied().unwrap_or(a.oben);
            return Some(Quelle::Kopplung);
        }
        self.liste_erwartet.clear();
        let quelle = liste_quelle(&[], self.liste_oben, alt_hoehe, a);
        self.liste_oben = a.oben;
        quelle
    }
}

/// Unsichtbare Ebene über der Abschrift: Strg/Cmd+Mausrad zoomt das Foto um die Mitte
/// seines Feldes (`FotoZoom`), wie das Mausrad im Foto (Pixel durch den
/// Skalierungsfaktor, [`rad_delta`]). Sonst geht alles an die Liste darunter (kein
/// eigener Zeiger, kein Fangen).
#[derive(Debug, Clone, Copy)]
pub struct ListenRad {
    /// Größe des Foto-Feldes; ohne (noch kein Foto) wird nicht gezoomt.
    pub feld: Option<Size>,
    /// Skalierungsfaktor des Fensters.
    pub skalierung: f32,
}

impl canvas::Program<Message> for ListenRad {
    type State = keyboard::Modifiers;

    fn update(
        &self,
        tasten: &mut keyboard::Modifiers,
        ereignis: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        match ereignis {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                *tasten = *m;
                None
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if !(tasten.command() || tasten.control()) {
                    return None;
                }
                cursor.position_in(bounds)?;
                let feld = self.feld?;
                let (_, dy) = rad_delta(*delta, self.skalierung);
                Some(
                    canvas::Action::publish(Message::FotoZoom {
                        faktor: FotoAnsicht::rad_faktor(dy),
                        um: Point::new(feld.width / 2.0, feld.height / 2.0),
                    })
                    .and_capture(),
                )
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _tasten: &keyboard::Modifiers,
        _renderer: &Renderer,
        _theme: &Theme,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        Vec::new()
    }

    fn mouse_interaction(
        &self,
        _tasten: &keyboard::Modifiers,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        mouse::Interaction::None
    }
}
