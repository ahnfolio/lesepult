//! Zwischenspeicher für decodierte Bilder (LRU): 64 Vorschauen, 6 Arbeitskopien.
//!
//! Schlüssel ist der Pfad der Bilddatei mit ihrer Änderungszeit (wie `_VORSCHAU` in
//! `pruefen.py`): Ändert sich die Arbeitskopie, passt der alte Eintrag nicht mehr.
//! Decodiert wird nie hier, sondern in `task::blockierend`; der Speicher nimmt nur fertige
//! `image::Handle` auf. `view` liest nur (ohne die Reihenfolge zu ändern), `update` merkt
//! und frischt auf.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::SystemTime;

use iced::widget::image;

/// Zahl der Vorschauen im Speicher.
pub const VORSCHAUEN: usize = 64;
/// Zahl der Arbeitskopien (volle Größe für die Foto-Ansicht) im Speicher.
pub const ARBEITSKOPIEN: usize = 6;
/// Größte Vorschau (Breite, Höhe), wie `im.thumbnail((320, 420))` in `pruefen.vorschau`.
pub const VORSCHAU_GROESSE: (u32, u32) = (320, 420);

/// Bilddatei und ihre Änderungszeit (im Hintergrund gelesen).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Schluessel {
    pub pfad: PathBuf,
    pub mtime: Option<SystemTime>,
}

/// Ein decodiertes Bild mit Größe in Pixeln.
#[derive(Debug, Clone, PartialEq)]
pub struct Bild {
    pub bild: image::Handle,
    pub breite: u32,
    pub hoehe: u32,
}

/// Kleinster LRU-Speicher: vorn das zuletzt Gemerkte, hinten fällt heraus.
#[derive(Debug, Clone)]
pub struct Lru<K, V> {
    grenze: usize,
    eintraege: VecDeque<(K, V)>,
}

impl<K: PartialEq + Clone, V> Lru<K, V> {
    pub fn neu(grenze: usize) -> Self {
        Lru {
            grenze: grenze.max(1),
            eintraege: VecDeque::new(),
        }
    }

    /// Wert zum Schlüssel, ohne die Reihenfolge zu ändern (für `view`).
    pub fn sehen(&self, k: &K) -> Option<&V> {
        self.eintraege.iter().find(|(s, _)| s == k).map(|(_, v)| v)
    }

    /// Schiebt den Eintrag nach vorn; `false`, wenn es ihn nicht gibt.
    pub fn auffrischen(&mut self, k: &K) -> bool {
        match self.eintraege.iter().position(|(s, _)| s == k) {
            Some(i) => {
                let e = self.eintraege.remove(i).expect("Eintrag");
                self.eintraege.push_front(e);
                true
            }
            None => false,
        }
    }

    /// Merkt den Wert vorn; gibt die Schlüssel zurück, die dafür herausfielen.
    pub fn merken(&mut self, k: K, v: V) -> Vec<K> {
        if let Some(i) = self.eintraege.iter().position(|(s, _)| *s == k) {
            self.eintraege.remove(i);
        }
        self.eintraege.push_front((k, v));
        let mut raus = Vec::new();
        while self.eintraege.len() > self.grenze {
            if let Some((k, _)) = self.eintraege.pop_back() {
                raus.push(k);
            }
        }
        raus
    }

    /// Entfernt alle Einträge, deren Schlüssel `weg` erfüllt; gibt ihre Schlüssel zurück.
    pub fn entfernen_wo(&mut self, weg: impl Fn(&K) -> bool) -> Vec<K> {
        let mut raus = Vec::new();
        self.eintraege.retain(|(k, _)| {
            let w = weg(k);
            if w {
                raus.push(k.clone());
            }
            !w
        });
        raus
    }

    /// Alle Schlüssel, vorn der zuletzt gemerkte.
    pub fn schluessel(&self) -> Vec<K> {
        self.eintraege.iter().map(|(k, _)| k.clone()).collect()
    }

    pub fn len(&self) -> usize {
        self.eintraege.len()
    }

    pub fn is_empty(&self) -> bool {
        self.eintraege.is_empty()
    }
}

/// Bildspeicher der App (für alle Tabs gemeinsam).
#[derive(Debug, Clone)]
pub struct Bildspeicher {
    vorschauen: Lru<Schluessel, Bild>,
    arbeitskopien: Lru<Schluessel, Bild>,
    /// Welche Datei zuletzt für eine Seite (Tab-Nummer, `rel`) galt.
    zuordnung: HashMap<(u64, String), Schluessel>,
}

impl Default for Bildspeicher {
    fn default() -> Self {
        Bildspeicher {
            vorschauen: Lru::neu(VORSCHAUEN),
            arbeitskopien: Lru::neu(ARBEITSKOPIEN),
            zuordnung: HashMap::new(),
        }
    }
}

impl Bildspeicher {
    /// Vorschau der Seite, falls im Speicher (nur lesen, für `view`).
    pub fn vorschau(&self, tab: u64, rel: &str) -> Option<&Bild> {
        let s = self.zuordnung.get(&(tab, rel.to_string()))?;
        self.vorschauen.sehen(s)
    }

    /// Schlüssel der Vorschau der Seite, wenn sie noch im Speicher ist. Der
    /// Hintergrund vergleicht ihn mit der Datei und decodiert nur bei Abweichung.
    pub fn bekannt(&self, tab: u64, rel: &str) -> Option<Schluessel> {
        let s = self.zuordnung.get(&(tab, rel.to_string()))?;
        self.vorschauen.sehen(s).map(|_| s.clone())
    }

    /// Merkt die Vorschau einer Seite. `bild == None` heißt „unverändert“: der
    /// vorhandene Eintrag rückt nach vorn; fehlt er inzwischen, wird die Zuordnung
    /// vergessen (dann lädt die nächste Wahl neu).
    pub fn vorschau_merken(
        &mut self,
        tab: u64,
        rel: &str,
        schluessel: Schluessel,
        bild: Option<Bild>,
    ) {
        let ort = (tab, rel.to_string());
        match bild {
            Some(b) => {
                // Dieselbe Datei mit anderer Änderungszeit ist veraltet: sofort weg.
                let mut raus = self
                    .vorschauen
                    .entfernen_wo(|k| k.pfad == schluessel.pfad && *k != schluessel);
                raus.extend(self.vorschauen.merken(schluessel.clone(), b));
                self.zuordnung.insert(ort, schluessel);
                self.zuordnung.retain(|_, s| !raus.contains(s));
            }
            None => {
                if self.vorschauen.auffrischen(&schluessel) {
                    self.zuordnung.insert(ort, schluessel);
                } else {
                    self.zuordnung.remove(&ort);
                }
            }
        }
    }

    /// Schiebt die Vorschau einer Seite nach vorn (beim Wählen).
    pub fn vorschau_auffrischen(&mut self, tab: u64, rel: &str) {
        if let Some(s) = self.zuordnung.get(&(tab, rel.to_string())) {
            let s = s.clone();
            self.vorschauen.auffrischen(&s);
        }
    }

    /// Arbeitskopie (volle Größe), falls im Speicher (nur lesen).
    pub fn arbeitskopie(&self, s: &Schluessel) -> Option<&Bild> {
        self.arbeitskopien.sehen(s)
    }

    /// Merkt eine decodierte Arbeitskopie (höchstens [`ARBEITSKOPIEN`]). Eine ältere
    /// Fassung derselben Datei (andere Änderungszeit) fällt dabei heraus.
    pub fn arbeitskopie_merken(&mut self, s: Schluessel, bild: Bild) {
        self.arbeitskopien
            .entfernen_wo(|k| k.pfad == s.pfad && *k != s);
        self.arbeitskopien.merken(s, bild);
    }

    /// Schlüssel der Arbeitskopien im Speicher (für den Hintergrund: Er decodiert nur,
    /// wenn die Datei mit ihrer Änderungszeit nicht darunter ist).
    pub fn arbeitskopie_schluessel(&self) -> Vec<Schluessel> {
        self.arbeitskopien.schluessel()
    }

    /// Schiebt eine Arbeitskopie nach vorn und gibt sie zurück.
    pub fn arbeitskopie_auffrischen(&mut self, s: &Schluessel) -> Option<&Bild> {
        if self.arbeitskopien.auffrischen(s) {
            self.arbeitskopien.sehen(s)
        } else {
            None
        }
    }

    /// Vergisst die Zuordnungen eines geschlossenen Tabs.
    pub fn tab_vergessen(&mut self, tab: u64) {
        self.zuordnung.retain(|(t, _), _| *t != tab);
    }

    /// Zahl der Vorschauen und Arbeitskopien im Speicher.
    pub fn groesse(&self) -> (usize, usize) {
        (self.vorschauen.len(), self.arbeitskopien.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn bild(n: u8) -> Bild {
        Bild {
            bild: image::Handle::from_rgba(1, 1, vec![n, n, n, 255]),
            breite: 1,
            hoehe: 1,
        }
    }

    fn s(name: &str, sekunden: u64) -> Schluessel {
        Schluessel {
            pfad: PathBuf::from(name),
            mtime: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(sekunden)),
        }
    }

    #[test]
    fn lru_wirft_das_aelteste_heraus() {
        let mut l = Lru::neu(3);
        for i in 0..3 {
            assert!(l.merken(i, i).is_empty());
        }
        assert!(l.auffrischen(&0));
        assert_eq!(l.merken(3, 3), vec![1], "1 war am längsten unberührt");
        assert_eq!(l.sehen(&0), Some(&0));
        assert_eq!(l.sehen(&1), None);
        assert_eq!(l.len(), 3);
        // Erneutes Merken ersetzt, ohne zu verdoppeln.
        assert!(l.merken(2, 20).is_empty());
        assert_eq!((l.len(), l.sehen(&2)), (3, Some(&20)));
    }

    #[test]
    fn vierundsechzig_vorschauen_sechs_arbeitskopien() {
        let mut b = Bildspeicher::default();
        for i in 0..70u64 {
            b.vorschau_merken(1, &format!("s{i}"), s(&format!("b{i}"), 1), Some(bild(1)));
            b.arbeitskopie_merken(s(&format!("b{i}"), 1), bild(2));
        }
        assert_eq!(b.groesse(), (VORSCHAUEN, ARBEITSKOPIEN));
        assert!(b.vorschau(1, "s0").is_none(), "herausgefallen");
        assert!(b.bekannt(1, "s0").is_none());
        assert!(b.vorschau(1, "s69").is_some());
        assert!(b.arbeitskopie(&s("b69", 1)).is_some());
        assert!(b.arbeitskopie(&s("b63", 1)).is_none());
        assert_eq!(b.zuordnung.len(), VORSCHAUEN, "Zuordnung räumt mit auf");
    }

    #[test]
    fn schluessel_mit_aenderungszeit() {
        let mut b = Bildspeicher::default();
        b.vorschau_merken(1, "a", s("bild", 1), Some(bild(1)));
        assert_eq!(b.bekannt(1, "a"), Some(s("bild", 1)));
        // Andere Änderungszeit = anderes Bild.
        b.vorschau_merken(1, "a", s("bild", 2), Some(bild(2)));
        assert_eq!(b.bekannt(1, "a"), Some(s("bild", 2)));
        assert!(b.arbeitskopie(&s("bild", 1)).is_none());
        // „Unverändert“ für einen herausgefallenen Schlüssel vergisst die Zuordnung.
        b.vorschau_merken(1, "b", s("weg", 1), None);
        assert!(b.vorschau(1, "b").is_none());
        // Tabs sind getrennt.
        assert!(b.vorschau(2, "a").is_none());
        b.tab_vergessen(1);
        assert!(b.vorschau(1, "a").is_none());
    }

    /// Ändert sich die Datei (neue Änderungszeit), fällt der alte Eintrag sofort heraus
    /// (Task-20-Review e), statt bis zur Verdrängung Platz zu belegen.
    #[test]
    fn veralteter_eintrag_faellt_beim_aendern_heraus() {
        let mut b = Bildspeicher::default();
        b.vorschau_merken(1, "a", s("bild", 1), Some(bild(1)));
        b.vorschau_merken(2, "a", s("bild", 1), Some(bild(1)));
        b.vorschau_merken(1, "a", s("bild", 2), Some(bild(2)));
        assert_eq!(b.groesse().0, 1, "nur die neue Fassung");
        assert!(
            b.vorschau(2, "a").is_none(),
            "Zuordnung auf die alte Fassung weg"
        );
        b.arbeitskopie_merken(s("kopie", 1), bild(1));
        b.arbeitskopie_merken(s("anders", 1), bild(1));
        b.arbeitskopie_merken(s("kopie", 2), bild(2));
        assert_eq!(b.groesse().1, 2);
        assert!(b.arbeitskopie(&s("kopie", 1)).is_none());
        assert!(b.arbeitskopie(&s("anders", 1)).is_some());
        let mut schluessel = b.arbeitskopie_schluessel();
        schluessel.sort_by(|x, y| x.pfad.cmp(&y.pfad));
        assert_eq!(schluessel, vec![s("anders", 1), s("kopie", 2)]);
    }
}
