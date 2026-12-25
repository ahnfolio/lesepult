//! Störungen des Dateisystems für Tests, auf jedem System echt nachgestellt: eine Datei,
//! deren Lesen hängt, eine, die sich nicht lesen lässt, und ein verknüpfter Ordner. Auch
//! von den App-Tests eingebunden (`lesepult-app/tests/gemeinsam`).

#![allow(dead_code)]

use std::path::Path;

/// Eine Datei, deren Lesen hängt, bis [`HaengendeDatei::freigeben`] kommt (wie eine
/// Nextcloud-Datei, die der Client nicht liefert). Unix: eine Röhre (FIFO) ohne Schreiber.
/// Windows: eine exklusive „opportunistische Sperre“ (Oplock Stufe 1); jedes weitere Öffnen
/// zum Lesen, Schreiben oder Löschen wartet dann im System, bis sie zurückgegeben ist.
pub struct HaengendeDatei {
    #[cfg(unix)]
    pfad: std::path::PathBuf,
    #[cfg(unix)]
    inhalt: Vec<u8>,
    #[cfg(windows)]
    sperre: windows::Oplock,
}

/// So lange wartet [`HaengendeDatei::freigeben`] höchstens auf einen Leser.
const LESER_FRIST: std::time::Duration = std::time::Duration::from_secs(10);

impl HaengendeDatei {
    /// Legt `pfad` hängend an; nach dem Freigeben liefert das Lesen `inhalt`.
    pub fn neu(pfad: &Path, inhalt: &[u8]) -> Self {
        #[cfg(unix)]
        {
            let ok = std::process::Command::new("mkfifo")
                .arg(pfad)
                .status()
                .unwrap()
                .success();
            assert!(ok, "mkfifo {}", pfad.display());
            HaengendeDatei {
                pfad: pfad.to_path_buf(),
                inhalt: inhalt.to_vec(),
            }
        }
        #[cfg(windows)]
        {
            std::fs::write(pfad, inhalt).unwrap();
            HaengendeDatei {
                sperre: windows::Oplock::neu(pfad),
            }
        }
    }

    /// Wartet, bis ein Leser an der Datei hängt (höchstens 10 s), und lässt ihn weiterlesen.
    /// Die Datei bleibt liegen (Unix: als FIFO; vor dem nächsten Lesen löschen).
    pub fn freigeben(self) {
        #[cfg(unix)]
        {
            let (fertig, warten) = std::sync::mpsc::channel();
            let HaengendeDatei { pfad, inhalt } = self;
            std::thread::spawn(move || {
                let _ = fertig.send(std::fs::write(&pfad, &inhalt));
            });
            warten
                .recv_timeout(LESER_FRIST)
                .expect("FIFO ohne Leser")
                .unwrap();
        }
        #[cfg(windows)]
        self.sperre.freigeben(LESER_FRIST);
    }

    /// Wie [`HaengendeDatei::freigeben`]; danach liegt unter `pfad` eine gewöhnliche Datei mit
    /// dem Inhalt. Unter Windows ist sie das schon und wird nicht angefasst: Der wartende
    /// Leser öffnet sie erst nach dem Freigeben und fände sonst nichts mehr.
    pub fn freigeben_und_liegenlassen(self) {
        #[cfg(unix)]
        {
            let (pfad, inhalt) = (self.pfad.clone(), self.inhalt.clone());
            self.freigeben();
            std::fs::remove_file(&pfad).unwrap();
            std::fs::write(&pfad, inhalt).unwrap();
        }
        #[cfg(windows)]
        self.freigeben();
    }

    /// Entfernt die Datei, an der ein Leser hängt. Unix: Der Leser hängt weiter (seine Röhre
    /// hat keinen Namen mehr). Windows löscht keine gesperrte Datei; dort liest er zu Ende.
    pub fn entfernen(self, pfad: &Path) {
        #[cfg(windows)]
        self.sperre.freigeben(LESER_FRIST);
        std::fs::remove_file(pfad).unwrap();
    }
}

/// Eine vorhandene Datei, die sich nicht lesen lässt, solange dieser Wert lebt. Unix: ohne
/// Rechte. Windows: anderswo exklusiv geöffnet, wie es ein Virenscanner tut (Fehler 32).
pub struct UnlesbareDatei {
    #[cfg(unix)]
    pfad: std::path::PathBuf,
    #[cfg(windows)]
    _offen: std::fs::File,
}

impl UnlesbareDatei {
    /// `None`, wenn der Test mit Rechten läuft, die jede Sperre übergehen (root).
    pub fn neu(pfad: &Path) -> Option<Self> {
        #[cfg(unix)]
        let sperre = {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(pfad, std::fs::Permissions::from_mode(0o000)).unwrap();
            UnlesbareDatei {
                pfad: pfad.to_path_buf(),
            }
        };
        #[cfg(windows)]
        let sperre = {
            use std::os::windows::fs::OpenOptionsExt;
            UnlesbareDatei {
                _offen: std::fs::File::options()
                    .read(true)
                    .share_mode(0)
                    .open(pfad)
                    .unwrap(),
            }
        };
        std::fs::read(pfad).is_err().then_some(sperre)
    }
}

#[cfg(unix)]
impl Drop for UnlesbareDatei {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.pfad, std::fs::Permissions::from_mode(0o644));
    }
}

/// Verknüpft den Ordner `echt` unter dem Namen `verweis`. Unix: symbolische Verknüpfung.
/// Windows: „Junction“ (geht anders als eine symbolische Verknüpfung ohne Administratorrechte).
pub fn ordner_verknuepfen(echt: &Path, verweis: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(echt, verweis).unwrap();
    #[cfg(windows)]
    {
        let aus = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(verweis)
            .arg(echt)
            .output()
            .unwrap();
        assert!(aus.status.success(), "mklink /J: {aus:?}");
    }
}

#[cfg(windows)]
mod windows {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_IO_PENDING, GetLastError, HANDLE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OVERLAPPED;
    use windows_sys::Win32::System::IO::{DeviceIoControl, OVERLAPPED};
    use windows_sys::Win32::System::Ioctl::FSCTL_REQUEST_OPLOCK_LEVEL_1;
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

    /// Exklusive opportunistische Sperre auf einer Datei (gehalten, bis die Datei zugeht).
    pub struct Oplock {
        datei: Option<std::fs::File>,
        /// Vom System beschrieben, solange die Anfrage läuft: feste Adresse.
        anfrage: Box<OVERLAPPED>,
        ereignis: HANDLE,
    }

    // SAFETY: Handles dürfen in jedem Thread benutzt werden; `Oplock` wird nie geteilt.
    unsafe impl Send for Oplock {}

    impl Oplock {
        pub fn neu(pfad: &Path) -> Self {
            let datei = std::fs::File::options()
                .read(true)
                .custom_flags(FILE_FLAG_OVERLAPPED)
                .open(pfad)
                .unwrap();
            // SAFETY: gültige Handles; `anfrage` liegt auf dem Heap und lebt so lange wie die
            // offene Datei (siehe `drop`).
            unsafe {
                let ereignis = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
                assert!(!ereignis.is_null());
                let mut anfrage: Box<OVERLAPPED> = Box::new(std::mem::zeroed());
                anfrage.hEvent = ereignis;
                let ok = DeviceIoControl(
                    datei.as_raw_handle() as HANDLE,
                    FSCTL_REQUEST_OPLOCK_LEVEL_1,
                    std::ptr::null(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut *anfrage,
                );
                let fehler = GetLastError();
                assert!(ok == 0 && fehler == ERROR_IO_PENDING, "Oplock: {fehler}");
                Oplock {
                    datei: Some(datei),
                    anfrage,
                    ereignis,
                }
            }
        }

        /// Wartet, bis jemand die Datei öffnen will, und gibt sie frei.
        pub fn freigeben(self, frist: Duration) {
            // SAFETY: `ereignis` ist bis `drop` offen.
            let r = unsafe { WaitForSingleObject(self.ereignis, frist.as_millis() as u32) };
            assert_eq!(r, WAIT_OBJECT_0, "Oplock ohne Leser");
        }
    }

    impl Drop for Oplock {
        fn drop(&mut self) {
            // Das Schließen beendet die Anfrage und meldet das Ereignis; erst danach darf der
            // Speicher von `anfrage` weg.
            drop(self.datei.take());
            // SAFETY: `ereignis` wird nur hier geschlossen.
            unsafe {
                WaitForSingleObject(self.anfrage.hEvent, 10_000);
                CloseHandle(self.ereignis);
            }
        }
    }
}
