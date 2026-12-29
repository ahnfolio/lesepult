//! Die Anordnung auf Englisch. In einer eigenen Datei, weil die Sprache fürs ganze Programm gilt.

mod gemeinsam;

use gemeinsam::{app_mit_dickert, senden, ui};
use lesepult_app::anordnung::AnordnungNachricht as N;
use lesepult_app::app::Message;
use lesepult_kern::anordnung::Bereich;
use sprache::Sprache;

#[test]
fn namen_und_menue() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    senden(&mut app, Message::SeiteOeffnen("VI/SAM_9001.json".into()));
    sprache::setzen(Sprache::Englisch);
    senden(&mut app, Message::Anordnung(N::Menue(Some(Bereich::Foto))));
    for da in ["Photo", "Text", "Tabs", "Separate window"] {
        assert!(ui(&app).find(da).is_ok(), "{da}");
    }
    sprache::setzen(Sprache::Deutsch);
}
