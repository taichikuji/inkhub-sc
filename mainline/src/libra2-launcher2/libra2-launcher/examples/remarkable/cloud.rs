//! The Cloud folder on a board with a private tree.
//!
//! The page, the scheduler and every path rule are the Kobo's, in
//! `libra2_launcher::cloud`: this module is the session's half of the
//! wiring, which the Kobo keeps inline in its own `lib.rs`. What differs
//! between the two boards is six paths and five sentences (the three
//! notices, the import's own success line and the page's setup line),
//! and those are `cloud::Paths` (a fact of the board) rather than
//! anything here.
//!
//! THE ROW APPEARS WHEN rclone IS STAGED, exactly as LocalSend's does.
//! The payload carries `bin/rclone`, the Settings entry is drawn from
//! that file being there, and a build that forgot it loses the entry
//! rather than offering a page that cannot run anything.
//!
//! The card question the Kobo asks (`card_is_mounted`, the sharer
//! holding the card) has no counterpart here: this tree is on /home and
//! nothing on this board takes it away. Connect over Wi-Fi and the USB
//! share both serve the same books through a server of ours while the
//! session keeps them.
use std::{cell::RefCell, path::Path, rc::Rc};
use libra2_launcher::{cloud::{self, Cloud, Paths}, MainWindow};
use slint::ComponentHandle;

/// This tree's locations.
pub fn paths(root: &Path) -> Paths { Paths::for_board(Some(root)) }

/// Is rclone staged in this tree? The Settings entry, the search row and
/// every action are drawn from this and from nothing else.
pub fn available(root: &Path) -> bool { paths(root).installed() }

/// The storage is always ours on this board: see the module note.
const CARD: bool = true;

pub fn attach(ui: &MainWindow, root: &Path) -> Rc<RefCell<Cloud>> {
    let state = Rc::new(RefCell::new(Cloud::new_in(paths(root))));
    {
        let state = state.clone();
        let weak = ui.as_weak();
        ui.on_cloud_action(move |action| {
            let Some(ui) = weak.upgrade() else { return };
            let mut c = state.borrow_mut();
            match action.as_str() {
                "open" => { c.reload(); if c.installed() { ui.set_open_card("".into()); ui.set_screen("cloud".into()); } }
                "import" => c.import(),
                // Both boards step the row through Cloud::next_account,
                // which is also where "there is nothing to switch to"
                // became a sentence rather than a silent press.
                "account" if c.child.is_none() => c.next_account(),
                "folder" if c.child.is_none() => {
                    c.editing = true;
                    ui.set_cloud_ask_text(c.config.folder.clone().into());
                    ui.set_cloud_ask_open(true);
                }
                "toggle" => {
                    if ui.get_cloud_enabled() {
                        match c.config.validate() {
                            Ok(()) if !c.accounts.is_empty() => { c.config.enabled = true; c.save(); }
                            _ => c.notice = "Import an account and choose its folder first.".into(),
                        }
                    } else {
                        c.config.enabled = false;
                        c.stop();
                        c.save();
                    }
                }
                "sync" => c.start(cloud::online(), CARD),
                "notes" => c.upload_notes(cloud::online(), CARD),
                "stop" => c.stop(),
                _ => {}
            }
            c.publish(&ui);
        });
    }
    {
        let state = state.clone();
        let weak = ui.as_weak();
        ui.on_cloud_ask_committed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut c = state.borrow_mut();
            let mut next = c.config.clone();
            next.folder = ui.get_cloud_ask_text().trim().to_string();
            match next.validate() {
                // A changed folder turns automatic sync off, for the
                // account's own reason: what would be mirrored next is
                // not what was mirrored last.
                Ok(()) => { next.enabled = false; c.config = next; c.save(); }
                Err(e) => c.notice = e,
            }
            c.editing = false;
            close(&ui);
            c.publish(&ui);
        });
    }
    {
        let state = state.clone();
        let weak = ui.as_weak();
        ui.on_cloud_ask_cancelled(move || {
            let Some(ui) = weak.upgrade() else { return };
            state.borrow_mut().editing = false;
            close(&ui);
        });
    }
    state.borrow().publish(ui);
    state
}

fn close(ui: &MainWindow) {
    ui.set_cloud_ask_open(false);
    ui.set_cloud_ask_text("".into());
}

/// One pass of the scheduler, at the rate the page itself asks for.
///
/// `holding` is true while the session is taking the panel away from
/// this loop (the sleep face, the way out), which is the one state a
/// transfer must not be started in. It is what this board answers
/// `Cloud::poll`'s `ours` with: the storage is ours to write to, and the
/// only thing that stands a transfer down is the session itself.
pub fn poll(state: &Rc<RefCell<Cloud>>, ui: &MainWindow, holding: bool) {
    if !state.borrow().due() { return; }
    let mut c = state.borrow_mut();
    c.poll(cloud::online(), CARD && !holding);
    c.publish(ui);
}

/// Stop a transfer before the panel goes: the Kobo's sleep path does the
/// same, and for the same reason.
pub fn pause(state: &Rc<RefCell<Cloud>>) { state.borrow_mut().pause(); }

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("inkhub-cloud-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("bin")).unwrap();
        root
    }

    /// The row's presence, which is the whole of what this board adds to
    /// the Kobo's page: staged means drawn, absent means absent.
    #[test]
    fn the_settings_entry_follows_the_staged_binary() {
        let root = scratch("row");
        assert!(!available(&root), "no entry before the payload stages rclone");
        std::fs::write(root.join("bin/rclone"), b"#!/bin/sh\n").unwrap();
        assert!(available(&root));
        // And the page the entry opens reads its state out of this tree.
        let cloud = Cloud::new_in(paths(&root));
        assert!(cloud.installed());
        assert_eq!(cloud.paths.state, root.join("data/cloud"));
        assert_eq!(cloud.paths.account, root.join("preferences/rclone.conf"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Every path this board writes is inside its own tree. The session
    /// has no card, no /apps-user and no /var/lib/libra2.
    #[test]
    fn nothing_the_page_touches_is_a_kobo_path() {
        let root = scratch("paths");
        let p = paths(&root);
        for path in [&p.binary, &p.import, &p.account, &p.state, &p.books, &p.notes] {
            assert!(path.starts_with(&root), "{} is outside the tree", path.display());
        }
        // Inside books/, which is what Connect to computer serves over
        // both transports: the tree's root is reachable over ssh alone,
        // and a setup step nothing can complete is not a setup step.
        assert_eq!(p.import, root.join("books/rclone.conf"));
        assert_eq!(p.books, root.join("books"));
        assert_eq!(p.notes, root.join("notes"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The storage question the Kobo asks does not exist here, and the
    /// scheduler must not be told otherwise: a transfer is refused only
    /// while the session is taking the panel.
    #[test]
    fn the_tree_is_never_taken_away_from_this_board() {
        assert!(CARD);
        let root = scratch("card");
        let mut cloud = Cloud::new_in(paths(&root));
        // Nothing is staged, so a sync says so rather than forking.
        cloud.start(false, CARD);
        assert_eq!(cloud.notice, paths(&root).not_installed);
        assert!(cloud.child.is_none());
        std::fs::write(root.join("bin/rclone"), b"#!/bin/sh\n").unwrap();
        let mut cloud = Cloud::new_in(paths(&root));
        cloud.start(false, CARD);
        assert_eq!(cloud.notice, "Connect to Wi-Fi to sync your cloud folder.");
        assert!(cloud.child.is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
