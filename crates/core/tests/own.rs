//! The user's own sounds on disk. By itself, as it changes where the program keeps its files.

use sixide_core::{Shared, banks, engine::Model, own, params::index};

#[test]
fn own_sounds_come_back() {
    let dir = std::env::temp_dir().join(format!("sixide-own-{}", std::process::id()));
    // SAFETY: the only test in this program, and it has started no thread.
    unsafe {
        for v in ["XDG_DATA_HOME", "HOME", "APPDATA"] {
            std::env::set_var(v, &dir);
        }
    }
    let shared = Shared::new();
    own::load(&shared).unwrap();
    shared.select(Model::J106, 6);
    shared.set(index::CUTOFF, 0.123_456_7);
    shared.set(index::HPF, 3.0);
    let made = shared.sound();
    own::save(&shared, 20, "  Mine ").unwrap();
    assert_eq!((shared.slot(), shared.name().as_str(), shared.is_edited()), (20, "Mine", false));
    shared.select(Model::J60, 120);
    own::save(&shared, 120, "Sixty").unwrap();

    // Another start of the program.
    let next = Shared::new();
    own::load(&next).unwrap();
    next.select(Model::J106, 20);
    assert_eq!((next.sound().values, next.name().as_str()), (made.values, "Mine"));
    assert_eq!(next.bank(Model::J60)[120].name, "Sixty");
    assert_eq!(next.bank(Model::J106)[6], banks::built_in(Model::J106)[6]);
    let own_ones = |s: &Shared| [Model::J60, Model::J106].map(|m| s.bank(m).iter().enumerate().filter(|(i, s)| own::is_own(s, *i)).count());
    assert_eq!(own_ones(&next), [1, 1]);

    own::bring_back(&next, Model::J106, 20).unwrap();
    assert_eq!(own_ones(&next), [1, 0]);
    assert_eq!(next.name(), "Mine", "the sound that plays stays");

    // A damaged file is left as it is.
    std::fs::write(own::file(), "{oh").unwrap();
    assert!(own::save(&next, 1, "New").is_err() && own::load(&next).is_err());
    assert_eq!(std::fs::read(own::file()).unwrap(), b"{oh");
    assert_eq!(own_ones(&next), [1, 0]);
    let _ = std::fs::remove_dir_all(dir);
}
