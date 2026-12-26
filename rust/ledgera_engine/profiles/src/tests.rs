use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

const A: &str = "0123456789abcdef0123456789abcdef";
const B: &str = "fedcba9876543210fedcba9876543210";

struct Folder(PathBuf);

impl Folder {
    fn new(profiles: &[&str]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("ledgera-profiles-{}-{number}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        let folder = Self(path);
        for id in profiles {
            folder.add(id);
        }
        folder
    }

    fn add(&self, name: &str) {
        let folder = self.0.join("profiles").join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(LEDGER_FILE), b"").unwrap();
    }

    fn store(&self) -> ProfileStore {
        ProfileStore::new(&self.0)
    }

    fn ids(&self) -> Vec<String> {
        let profiles = self.store().read().unwrap();
        profiles.all.into_iter().map(|profile| profile.id).collect()
    }

    fn text(&self) -> String {
        fs::read_to_string(list_path(&self.0)).unwrap()
    }

    fn put(&self, text: &str) {
        fs::write(list_path(&self.0), text).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn an_installation_without_a_list_has_the_ledger_it_always_had() {
    let folder = Folder::new(&[]);
    let profiles = folder.store().read().unwrap();
    assert_eq!(profiles.last, FIRST_ID);
    assert_eq!(
        profiles.all,
        [Profile {
            id: FIRST_ID.into(),
            name: String::new(),
            colour: String::new(),
            archived_at: None,
            ledger: folder.0.join("ledgera.db"),
        }]
    );
    assert!(!list_path(&folder.0).exists(), "reading writes nothing");
}

#[test]
fn a_change_is_there_after_a_restart() {
    let folder = Folder::new(&[A]);
    let store = folder.store();
    store.rename(A, "  Германия ").unwrap();
    store.set_colour(A, "teal").unwrap();
    store.archive(FIRST_ID, 1_790_000_000).unwrap();
    store.opened(A).unwrap();

    let profiles = folder.store().read().unwrap();
    assert_eq!(profiles.last, A);
    let get = |id| find(&profiles, id).unwrap();
    assert_eq!((&*get(A).name, &*get(A).colour), ("Германия", "teal"));
    assert_eq!(
        get(A).ledger,
        folder.0.join("profiles").join(A).join("ledgera.db")
    );
    assert_eq!(get(FIRST_ID).archived_at, Some(1_790_000_000));

    store.restore(FIRST_ID).unwrap();
    let profiles = folder.store().read().unwrap();
    assert_eq!(find(&profiles, FIRST_ID).unwrap().archived_at, None);
    assert!(!folder.0.join("profiles.json.new").exists());
}

#[test]
fn a_lost_or_damaged_list_is_put_together_from_the_folders() {
    let folder = Folder::new(&[B, A]);
    assert_eq!(folder.ids(), [FIRST_ID, A, B]);

    for damaged in [
        "",
        "{\"v\":1,\"profiles\":[{\"id\"",
        "[]",
        "{\"v\":1,\"profiles\":7}",
    ] {
        folder.put(damaged);
        assert_eq!(folder.ids(), [FIRST_ID, A, B], "{damaged}");
        folder.store().rename(B, "Второй").unwrap();
        assert!(folder.text().contains("Второй"));
        let kept = fs::read_to_string(folder.0.join("profiles.json.damaged")).unwrap();
        assert_eq!(kept, damaged);
    }
}

#[test]
fn only_folders_with_a_ledger_are_profiles() {
    let folder = Folder::new(&[A]);
    folder.add(&format!(".new-{B}"));
    folder.add("main");
    folder.add(&B.to_uppercase());
    fs::create_dir_all(folder.0.join("profiles").join(B)).unwrap();
    assert_eq!(folder.ids(), [FIRST_ID, A]);
}

#[test]
fn an_entry_without_a_ledger_waits_for_it_unseen() {
    let folder = Folder::new(&[A, B]);
    folder.store().rename(A, "Поездка").unwrap();
    folder.store().opened(A).unwrap();
    let (ledger, away) = (folder.0.join("profiles").join(A), folder.0.join("away"));
    fs::rename(&ledger, &away).unwrap();
    let profiles = folder.store().read().unwrap();
    assert_eq!(profiles.last, FIRST_ID);
    assert_eq!(folder.store().rename(A, "x"), Err(ProfileError::Unknown));

    folder.store().rename(B, "Другой").unwrap();
    fs::rename(&away, &ledger).unwrap();
    let profiles = folder.store().read().unwrap();
    assert_eq!(find(&profiles, A).unwrap().name, "Поездка");
    assert_eq!(profiles.last, A);
}

#[test]
fn a_list_cannot_lead_outside_the_folder_or_show_a_ledger_twice() {
    let folder = Folder::new(&[A]);
    folder.put(&format!(
        r#"{{"v":1,"last":"../x","profiles":[{{"id":"../x"}},{{"id":"{A}","name":"1"}},{{"id":"{A}","name":"2"}}]}}"#
    ));
    assert_eq!(folder.ids(), [FIRST_ID, A]);
    assert_eq!(folder.store().read().unwrap().last, FIRST_ID);
}

#[test]
fn one_profile_stays_out_of_the_archive() {
    let folder = Folder::new(&[A]);
    let store = folder.store();
    store.archive(A, 5).unwrap();
    assert_eq!(store.archive(FIRST_ID, 6), Err(ProfileError::LastActive));
    store.archive(A, 7).unwrap();
    let profiles = store.read().unwrap();
    assert_eq!(find(&profiles, A).unwrap().archived_at, Some(5));
}

#[test]
fn names_and_colours_are_checked() {
    let folder = Folder::new(&[]);
    let store = folder.store();
    for name in ["", "  ", "a\nb", &"я".repeat(41)] {
        assert_eq!(store.rename(FIRST_ID, name), Err(ProfileError::NameInvalid));
    }
    store.rename(FIRST_ID, &"я".repeat(40)).unwrap();
    for colour in ["Teal", "#fff", "a-very-long-colour"] {
        assert_eq!(
            store.set_colour(FIRST_ID, colour),
            Err(ProfileError::ColourInvalid)
        );
    }
    assert_eq!(store.opened(A), Err(ProfileError::Unknown));
}

#[test]
fn what_another_build_wrote_is_kept() {
    let folder = Folder::new(&[A]);
    folder.put(&format!(
        r#"{{"v":1,"last":"{A}","sort":"name","profiles":[{{"id":"{A}","name":"1","icon":"plane"}}]}}"#
    ));
    folder.store().rename(A, "2").unwrap();
    assert!(folder.text().contains("\"sort\": \"name\""));
    assert!(folder.text().contains("\"icon\": \"plane\""));

    let newer = format!(r#"{{"v":2,"last":"{A}","profiles":[{{"id":"{A}","name":"1"}}]}}"#);
    folder.put(&newer);
    assert_eq!(folder.store().read().unwrap().last, A);
    assert_eq!(folder.store().rename(A, "3"), Err(ProfileError::Newer));
    folder.put(r#"{"v":2,"profiles":{}}"#);
    assert_eq!(folder.ids(), [FIRST_ID, A]);
    assert_eq!(folder.store().opened(A), Err(ProfileError::Newer));
}

#[test]
fn a_new_profile_appears_whole_and_after_the_others() {
    let folder = Folder::new(&[A]);
    folder.store().rename(A, "Work").unwrap();
    let draft = folder.store().draft(B, " Spain ", "teal").unwrap();
    fs::write(draft.ledger(), b"ledger").unwrap();
    assert_eq!(folder.ids(), [FIRST_ID, A]);
    let made = draft.finish().unwrap();
    assert_eq!(
        (made.name.as_str(), made.colour.as_str()),
        ("Spain", "teal")
    );
    assert_eq!(fs::read(&made.ledger).unwrap(), b"ledger");
    assert_eq!(folder.ids(), [FIRST_ID, A, B]);
    folder.store().rename(FIRST_ID, "Home").unwrap();
    assert_eq!(folder.ids(), [FIRST_ID, A, B], "a name moves nothing");
    let folders = fs::read_dir(folder.0.join("profiles")).unwrap().count();
    assert_eq!(folders, 2);
}

#[test]
fn whatever_stops_the_creation_leaves_no_profile() {
    let folder = Folder::new(&[]);
    let store = folder.store();
    store.rename(FIRST_ID, "Home").unwrap();
    let before = folder.text();
    // Given up half way.
    let draft = store.draft(A, "Spain", "").unwrap();
    fs::write(draft.ledger(), b"half").unwrap();
    drop(draft);
    // No ledger was built.
    assert!(store.draft(A, "Spain", "").unwrap().finish().is_err());
    assert_eq!(folder.text(), before);
    assert_eq!(folder.ids(), [FIRST_ID]);
    // The app was killed: before the entry was written, and after it.
    for killed_late in [false, true] {
        let draft = store.draft(A, "Spain", "").unwrap();
        fs::write(draft.ledger(), b"half").unwrap();
        if killed_late {
            draft.describe(true).unwrap();
        }
        std::mem::forget(draft);
        assert_eq!(folder.ids(), [FIRST_ID]);
        store.clear_drafts().unwrap();
        assert_eq!(fs::read_dir(folder.0.join("profiles")).unwrap().count(), 0);
        assert_eq!(folder.ids(), [FIRST_ID]);
    }
}

#[test]
fn a_profile_that_cannot_be_described_is_refused_before_its_ledger_is_built() {
    let folder = Folder::new(&[A]);
    let store = folder.store();
    let refused = |id, name, colour| store.draft(id, name, colour).unwrap_err();
    assert_eq!(refused(B, "  ", ""), ProfileError::NameInvalid);
    assert_eq!(refused(B, "Spain", "#fff"), ProfileError::ColourInvalid);
    assert_eq!(refused("../x", "Spain", ""), ProfileError::Unknown);
    assert!(matches!(refused(A, "Spain", ""), ProfileError::Failed(_)));
    folder.put(r#"{"v": 2}"#);
    assert_eq!(refused(B, "Spain", ""), ProfileError::Newer);
    assert_eq!(fs::read_dir(folder.0.join("profiles")).unwrap().count(), 1);
}

#[test]
fn a_deleted_profile_goes_with_its_folder() {
    let folder = Folder::new(&[A, B]);
    let store = folder.store();
    store.rename(A, "Old").unwrap();
    store.opened(A).unwrap();
    store.delete(A).unwrap();
    assert_eq!(folder.ids(), [FIRST_ID, B]);
    assert!(!folder.text().contains(A));
    assert_eq!(store.read().unwrap().last, FIRST_ID);
    assert_eq!(fs::read_dir(folder.0.join("profiles")).unwrap().count(), 1);
    assert_eq!(store.delete(A), Err(ProfileError::Unknown));

    // Cut short after the profile was gone: the next start clears the rest.
    let gone = folder.0.join("profiles").join(format!(".old-{A}"));
    fs::create_dir_all(gone.join("backups")).unwrap();
    assert_eq!(folder.ids(), [FIRST_ID, B]);
    store.clear_drafts().unwrap();
    assert!(!gone.exists());
}

#[test]
fn the_first_and_the_last_active_profile_stay() {
    let folder = Folder::new(&[A]);
    let store = folder.store();
    assert_eq!(store.delete(FIRST_ID), Err(ProfileError::First));
    store.archive(FIRST_ID, 5).unwrap();
    assert_eq!(store.delete(A), Err(ProfileError::LastActive));
    folder.put(r#"{"v": 2}"#);
    assert_eq!(store.delete(A), Err(ProfileError::Newer));
    assert_eq!(folder.ids(), [FIRST_ID, A]);
}
