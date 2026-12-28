//! Was ein Zusatz vom Projekt sieht (`Kontext`) und ändern darf (`KontextMut`).

use lesepult_kern::ort::Projekt;
use lesepult_kern::seite::Seite;

use crate::app::Workspace;
use crate::pruefen::OffeneSeite;

/// Lesender Zugriff: Projekt, offene Seite, aktiver Workspace.
#[derive(Debug, Clone, Copy)]
pub struct Kontext<'a> {
    pub projekt: &'a Projekt,
    pub seite: Option<&'a OffeneSeite>,
    pub workspace: Workspace,
}

/// Schreibender Zugriff für `update` und die Rückrufe. Die offene Seite ändert nur
/// [`KontextMut::seite_aendern`] (das setzt zentral `geaendert`); lesen geht über
/// [`KontextMut::seite`].
#[derive(Debug)]
pub struct KontextMut<'a> {
    pub projekt: &'a Projekt,
    seite: Option<&'a mut OffeneSeite>,
    pub workspace: Workspace,
    /// Regel R40: Eine andere Seite wird geladen; die offene ändert sich nicht.
    gesperrt: bool,
    /// Eine Änderung wurde wegen der Sperre abgelehnt.
    abgelehnt: bool,
}

impl<'a> KontextMut<'a> {
    pub fn neu(
        projekt: &'a Projekt,
        seite: Option<&'a mut OffeneSeite>,
        workspace: Workspace,
    ) -> KontextMut<'a> {
        KontextMut {
            projekt,
            seite,
            workspace,
            gesperrt: false,
            abgelehnt: false,
        }
    }

    /// Sperrt Änderungen (R40: eine andere Seite wird gerade geladen).
    pub fn sperren(&mut self) {
        self.gesperrt = true;
    }

    /// Ob [`KontextMut::seite_aendern`] wegen der Sperre abgelehnt hat.
    pub fn abgelehnt(&self) -> bool {
        self.abgelehnt
    }

    /// Die offene Seite, nur zum Lesen.
    pub fn seite(&self) -> Option<&OffeneSeite> {
        self.seite.as_deref()
    }

    /// Ändert die offene Seite und kennzeichnet sie zentral als geändert
    /// (`OffeneSeite::geaendert`); ein Zusatz setzt das Kennzeichen nie selbst.
    /// `false`, wenn keine Seite offen ist oder Änderungen gesperrt sind
    /// ([`KontextMut::sperren`]); dann wird `f` nicht aufgerufen.
    pub fn seite_aendern(&mut self, f: impl FnOnce(&mut Seite)) -> bool {
        self.seite_aendern_als(tr!("Änderung", "Change"), f)
    }

    /// Wie [`KontextMut::seite_aendern`], mit der Beschreibung des Rückgängig-Schritts
    /// („Rückgängig: `text`“); aufeinanderfolgende Änderungen mit demselben Zusatz bündeln
    /// sich zu einem Schritt (`OffeneSeite::aendern_als`).
    pub fn seite_aendern_als(&mut self, text: &str, f: impl FnOnce(&mut Seite)) -> bool {
        if self.gesperrt {
            self.abgelehnt = true;
            return false;
        }
        match self.seite.as_deref_mut() {
            Some(offen) => {
                offen.aendern_als(text, f);
                true
            }
            None => false,
        }
    }

    /// Lesende Sicht auf denselben Zustand.
    pub fn lesen(&self) -> Kontext<'_> {
        Kontext {
            projekt: self.projekt,
            seite: self.seite.as_deref(),
            workspace: self.workspace,
        }
    }
}
