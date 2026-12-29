//! Register Listen as BlueZ's actual player, including playback state. Remote
//! controls then arrive over D-Bus and headphones know whether to send Pause.
use libra2_ui::input::MediaKey;
use std::{
    collections::HashMap,
    sync::{mpsc, Arc, Mutex},
    thread,
    time::Duration,
};
use zbus::{
    blocking::{connection::Builder, Connection},
    zvariant::{ObjectPath, Value},
};

const PATH: &str = "/org/inkhub/Listen";
const INTERFACE: &str = "org.mpris.MediaPlayer2.Player";

struct Player {
    playing: Arc<Mutex<bool>>,
    keys: mpsc::Sender<MediaKey>,
}
#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn play(&self) {
        let _ = self.keys.send(MediaKey::Play);
    }
    fn pause(&self) {
        let _ = self.keys.send(MediaKey::Pause);
    }
    fn play_pause(&self) {
        let _ = self.keys.send(MediaKey::Toggle);
    }
    fn stop(&self) {
        let _ = self.keys.send(MediaKey::Stop);
    }
    fn next(&self) {
        let _ = self.keys.send(MediaKey::Next);
    }
    fn previous(&self) {
        let _ = self.keys.send(MediaKey::Previous);
    }
    #[zbus(property)]
    fn playback_status(&self) -> &str {
        playback_status(*self.playing.lock().unwrap())
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}
fn playback_status(playing: bool) -> &'static str {
    if playing {
        "Playing"
    } else {
        "Paused"
    }
}
fn properties(playing: bool) -> HashMap<&'static str, Value<'static>> {
    let mut properties = HashMap::new();
    properties.insert("PlaybackStatus", Value::from(playback_status(playing)));
    properties.insert("Identity", Value::from("Listen"));
    for key in [
        "CanPlay",
        "CanPause",
        "CanGoNext",
        "CanGoPrevious",
        "CanControl",
    ] {
        properties.insert(key, Value::from(true));
    }
    properties
}
fn register(connection: &Connection, playing: bool) -> zbus::Result<()> {
    connection.call_method(
        Some("org.bluez"),
        "/org/bluez/hci0",
        Some("org.bluez.Media1"),
        "RegisterPlayer",
        &(ObjectPath::try_from(PATH)?, properties(playing)),
    )?;
    Ok(())
}
pub struct MediaPlayer {
    updates: mpsc::Sender<bool>,
    pub keys: mpsc::Receiver<MediaKey>,
    last: Option<bool>,
}
impl MediaPlayer {
    pub fn new() -> Self {
        let (updates, rx) = mpsc::channel();
        let (keys_tx, keys) = mpsc::channel();
        thread::spawn(move || {
            let playing = Arc::new(Mutex::new(false));
            let mut connection: Option<Connection> = None;
            let mut owner = String::new();
            let mut owner_check = std::time::Instant::now();
            let mut last_status = None;
            loop {
                match rx
                    .recv_timeout(owner_check.saturating_duration_since(std::time::Instant::now()))
                {
                    Ok(value) => *playing.lock().unwrap() = value,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                let value = *playing.lock().unwrap();
                if std::time::Instant::now() >= owner_check {
                    owner_check = std::time::Instant::now() + Duration::from_secs(30);
                    if connection.as_ref().map_or(true, Connection::is_closed) {
                        connection = (|| -> zbus::Result<Connection> {
                            Builder::system()?
                                .method_timeout(Duration::from_secs(5))
                                .serve_at(
                                    PATH,
                                    Player {
                                        playing: playing.clone(),
                                        keys: keys_tx.clone(),
                                    },
                                )?
                                .build()
                        })()
                        .map_err(|e| {
                            eprintln!("Listen: Bluetooth player connection unavailable: {e}")
                        })
                        .ok();
                        owner.clear();
                    }
                    if let Some(conn) = &connection {
                        let current = conn
                            .call_method(
                                Some("org.freedesktop.DBus"),
                                "/org/freedesktop/DBus",
                                Some("org.freedesktop.DBus"),
                                "GetNameOwner",
                                &("org.bluez",),
                            )
                            .and_then(|m| m.body().deserialize::<String>())
                            .unwrap_or_default();
                        if !current.is_empty() && current != owner {
                            match register(conn, value) {
                                Ok(()) => {
                                    owner = current;
                                    eprintln!(
                                        "Listen: Bluetooth player registered on {:?}",
                                        conn.unique_name()
                                    );
                                }
                                Err(e) => eprintln!("Listen: Bluetooth player unavailable: {e}"),
                            }
                        }
                    }
                }
                // Only changes need a signal; keep the control subscriber asleep otherwise.
                if let Some(conn) = &connection {
                    // The receiver is updated by the main loop only when playback changes.
                    // A cached value avoids sending a signal on each timeout.
                    let status = playback_status(value);
                    let mut changed = HashMap::new();
                    changed.insert("PlaybackStatus", Value::from(status));
                    if last_status != Some(value) {
                        last_status = Some(value);
                        let _ = conn.emit_signal(
                            None::<&str>,
                            PATH,
                            "org.freedesktop.DBus.Properties",
                            "PropertiesChanged",
                            &(INTERFACE, changed, Vec::<String>::new()),
                        );
                    }
                }
            }
            // Dropping the connection unregisters the player, including on app exit.
        });
        Self {
            updates,
            keys,
            last: None,
        }
    }
    pub fn update(&mut self, playing: bool) {
        if self.last != Some(playing) {
            self.last = Some(playing);
            let _ = self.updates.send(playing);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remote_commands_keep_explicit_play_and_pause_semantics() {
        let (tx, rx) = mpsc::channel();
        let player = Player {
            playing: Arc::new(Mutex::new(false)),
            keys: tx,
        };
        player.play();
        player.pause();
        player.play_pause();
        assert!(matches!(rx.recv().unwrap(), MediaKey::Play));
        assert!(matches!(rx.recv().unwrap(), MediaKey::Pause));
        assert!(matches!(rx.recv().unwrap(), MediaKey::Toggle));
        assert_eq!(player.playback_status(), "Paused");
        *player.playing.lock().unwrap() = true;
        assert_eq!(player.playback_status(), "Playing");
    }
}
