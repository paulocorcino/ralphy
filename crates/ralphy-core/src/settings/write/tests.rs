use std::cell::Cell;
use std::time::Duration;

use anyhow::bail;
use ralphy_proc_util::shared_file::lock_beside_within;

use super::*;

fn workspace() -> (Workspace, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a temp folder");
    (Workspace::new(dir.path()), dir)
}

fn set_base(ws: &Workspace) -> Result<()> {
    Settings::update(ws, |s| {
        s.base_branch = Some("dev".into());
        Ok(())
    })
}

/// The names in `.ralphy/`, sorted.
fn names(ws: &Workspace) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(ws.ralphy_dir())
        .expect("the folder")
        .map(|entry| {
            let name = entry.expect("an entry").file_name();
            name.into_string().expect("a text name")
        })
        .collect();
    names.sort();
    names
}

/// The settings are read once the lock is held, so what the writer before this
/// one saved is kept; and the lock is held until the save.
#[test]
fn an_update_keeps_what_the_writer_before_it_saved() {
    let (ws, _dir) = workspace();
    let other = Settings {
        remote_control: Some(true),
        ..Settings::default()
    };
    let wait_for_the_other_writer = |path: &Path| {
        other.save(&ws)?;
        lock_beside(path)
    };
    let held = Cell::new(false);
    let change = |s: &mut Settings| {
        let next_writer = lock_beside_within(&ws.settings_path(), Duration::ZERO);
        held.set(next_writer.is_err());
        s.base_branch = Some("dev".into());
        Ok(())
    };
    Settings::update_with(&ws, wait_for_the_other_writer, change).expect("the update");
    assert!(held.get(), "the next writer waits");
    let saved = Settings::load(&ws).expect("the settings");
    assert_eq!(saved.base_branch.as_deref(), Some("dev"));
    assert_eq!(saved.remote_control, Some(true));
}

#[test]
fn a_refused_change_leaves_no_file() {
    let (ws, _dir) = workspace();
    Settings::update(&ws, |_| bail!("no")).expect_err("the change is refused");
    assert!(!ws.ralphy_dir().exists());
}

/// A save replaces the file with a new one: a handle opened before it still
/// reads the old text. A failed save keeps the old file and no other.
#[test]
fn a_save_replaces_the_file_whole_and_leaves_no_temp_file() {
    use std::io::Read as _;
    let (ws, _dir) = workspace();
    Settings::default().save(&ws).expect("the first save");
    let path = ws.settings_path();
    let before = fs::read_to_string(&path).expect("the old text");
    let mut open = File::open(&path).expect("a reader");
    set_base(&ws).expect("the second save");
    let mut seen = String::new();
    open.read_to_string(&mut seen).expect("the reader reads");
    assert_eq!(seen, before);
    assert_eq!(names(&ws), ["settings.json", "settings.json.lock"]);

    drop(open);
    fs::remove_file(&path).expect("the file goes");
    fs::create_dir(&path).expect("a folder in its place");
    Settings::default()
        .save(&ws)
        .expect_err("a folder is there");
    assert_eq!(names(&ws), ["settings.json", "settings.json.lock"]);
}

#[test]
fn a_save_refuses_a_read_only_file() {
    let (ws, _dir) = workspace();
    Settings::default().save(&ws).expect("the first save");
    let path = ws.settings_path();
    let writable = fs::metadata(&path).expect("the file").permissions();
    let mut read_only = writable.clone();
    read_only.set_readonly(true);
    fs::set_permissions(&path, read_only).expect("read-only");
    let refused = Settings::default().save(&ws).expect_err("read-only");
    fs::set_permissions(&path, writable).expect("writable, so the folder can go");
    assert!(refused.to_string().ends_with("is read-only"), "{refused}");
}

/// Make `link` point at `target`; `false` when this machine gives no right to.
fn linked(target: &str, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target, link);
    if let Err(e) = &made {
        eprintln!("skipped: no symbolic link here: {e}");
    }
    made.is_ok()
}

/// A new computer with linked dotfiles: the links are there, the file is not.
/// The lock is beside the file, for all the links that lead to it.
#[test]
fn an_update_makes_the_file_at_the_end_of_the_links() {
    let (ws, dir) = workspace();
    let real = dir.path().join("dotfiles").join("shared.json");
    fs::create_dir_all(dir.path().join("dotfiles")).expect("the folder of the target");
    fs::create_dir_all(ws.ralphy_dir()).expect("the folder");
    let sep = std::path::MAIN_SEPARATOR;
    let second = dir.path().join("second.json");
    if !linked(&format!("..{sep}second.json"), &ws.settings_path())
        || !linked(&format!("dotfiles{sep}shared.json"), &second)
    {
        return;
    }
    set_base(&ws).expect("the first update");
    let text = fs::read_to_string(&real).expect("the target");
    assert!(text.contains("dev"), "{text}");
    set_base(&ws).expect("an update of the file that is there");
    assert!(ws.settings_path().is_symlink() && second.is_symlink());
    assert_eq!(names(&ws), ["settings.json"], "no lock beside the link");
    assert!(real.with_extension("json.lock").exists());
}

#[cfg(unix)]
#[test]
fn a_save_keeps_the_link_and_the_mode() {
    use std::os::unix::fs::PermissionsExt as _;
    let (ws, dir) = workspace();
    let real = dir.path().join("shared.json");
    fs::write(&real, "{}").expect("the target");
    fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).expect("its mode");
    fs::create_dir_all(ws.ralphy_dir()).expect("the folder");
    std::os::unix::fs::symlink(&real, ws.settings_path()).expect("the link");
    set_base(&ws).expect("the update");
    assert!(ws.settings_path().is_symlink());
    let text = fs::read_to_string(&real).expect("the target");
    assert!(text.contains("dev"), "{text}");
    let mode = fs::metadata(&real)
        .expect("the target")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o640);
}
