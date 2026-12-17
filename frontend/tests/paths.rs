//! Short paths, for the folder pill and the header.

#![cfg(unix)]

use std::{env, path::Path};

use codez_app::paths::short_path;

#[test]
fn the_home_folder_is_a_tilde() {
    let home = env::home_dir().unwrap();
    assert_eq!(short_path(&home, 40), "~");
    assert_eq!(short_path(&home.join("Work/api"), 40), "~/Work/api");
    assert_eq!(short_path(Path::new("/Volumes/Work/api"), 40), "/Volumes/Work/api");
}

#[test]
fn the_middle_gives_way_first() {
    let path = Path::new("/Volumes/Workspace/clients/acme/api");
    assert_eq!(short_path(path, 35), "/Volumes/Workspace/clients/acme/api");
    assert_eq!(short_path(path, 34), "/…/Workspace/clients/acme/api");
    assert_eq!(short_path(path, 14), "/…/acme/api");
    assert_eq!(short_path(path, 3), "/…/api", "the folder's own name is always whole");
    assert_eq!(short_path(Path::new("/a-long-name"), 3), "/a-long-name");
}
