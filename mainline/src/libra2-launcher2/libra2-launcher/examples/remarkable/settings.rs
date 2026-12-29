//! Explain capabilities that have not yet been integrated with the stock OS.
use libra2_launcher::MainWindow;
use slint::ComponentHandle;

fn notice(ui: &MainWindow, title: &str, back: &str, lines: &[&str]) {
    ui.set_open_card("".into());
    ui.set_device_notice_title(title.into());
    ui.set_device_notice_back(back.into());
    ui.set_device_notice_body(lines.join("\n\n").into());
    ui.set_screen("device-notice".into());
}

pub fn attach(ui: &MainWindow) {
    // PRESS AND HOLD IS NOT CONFIGURED ON EITHER TABLET, and on this board
    // that is measured rather than assumed. The Kobo has two gestures
    // because its PMIC classifies them: a short push arrives as KEY_POWER
    // and a mid push as KEY_POWER2, and the second is S46libra2-powerkey's
    // power off (src/power.rs, LONG_PRESS). The reMarkable 2's power node
    // is 30370000.snvs:snvs-powerkey and it offers KEY_POWER and nothing
    // else (`B: KEY=100000 0 0 0` in /proc/bus/input/devices, read on the
    // unit on 17 September 2026), so a hold here is a duration somebody
    // would have to measure against the SNVS block's own long-press, which
    // nothing on this board has. A row claiming an action would be a claim
    // about hardware behaviour nobody has watched.
    //
    // AND WHEN SOMEBODY DOES MEASURE IT, THE ANSWER BELONGS IN
    // `DeviceProfile` beside `usb_gadget_iface`, not in this file. One row
    // is decided in two layers today: the Kobo answers it from a .slint
    // default ("Power off") and both ports answer it from this literal, in
    // a file the two tablets share. A profile field would make it one
    // board fact read in one place, which is what round 7 did to the
    // gadget interface. It is not that today because there is nothing
    // measured to put in the field.
    ui.set_power_hold_action("Not configured".into());
    // THE TWO TIMER ROWS AND THE POWER NOTICE ARE timers.rs's, and they
    // were written here as well until round 7. timers::attach runs
    // immediately after this and publishes all three from the daemon, so
    // these lines only ever decided what the page said for the few
    // microseconds between the two calls - and they said a sentence
    // ("Automatic sleep and power-off are not enabled in this development
    // build") that stopped being true the moment powerd was installed.
    ui.set_wifi_help_lines(slint::ModelRc::new(slint::VecModel::from(vec![
        "Saved networks reconnect automatically while Wi-Fi is on.".into(),
        "Wi-Fi stays on while this development session is awake. Automatic idle shutoff is not enabled.".into(),
        "The reMarkable system manages the radio during sleep.".into(),
    ])));
    ui.set_time_help_lines(slint::ModelRc::new(slint::VecModel::from(vec![
        "The reMarkable system sets the clock when online.".into(),
        "Choose your time zone and clock format here.".into(),
        "Set the date and time manually when offline.".into(),
    ])));
    ui.set_share_sync_word("Not available".into());
    macro_rules! explain {
        ($callback:ident, $title:literal, $back:literal, $($line:literal),+ $(,)?) => {{
            let weak=ui.as_weak();
            ui.$callback(move || if let Some(ui)=weak.upgrade() {
                notice(&ui,$title,$back,&[$($line),+]);
            });
        }};
    }
    explain!(on_wifi_idle_changed,"Wi-Fi power saving","wifi",
        "Automatic Wi-Fi idle shutoff is not enabled in this development session.",
        "The Wi-Fi switch works normally. Turning it off also closes the development connection.");


}

/// Physical page keys follow the same bounds as each Settings pager.
pub fn page_by(ui: &MainWindow, by: i32) {
    if !ui.get_open_card().is_empty() || ui.get_keyboard_showing()
        || (ui.get_screen()=="power" && !ui.get_power_drop().is_empty()) { return; }
    match ui.get_screen().as_str() {
        "addapps" => ui.set_addapps_page((ui.get_addapps_page()+by).clamp(0,(ui.get_addapps_pages()-1).max(0))),
        "time-zone" => ui.invoke_zone_turned((ui.get_zone_page()+by).clamp(0,(ui.get_zone_pages()-1).max(0))),
        "power" => ui.set_power_page((ui.get_power_page()+by).clamp(0,1)),
        "device" => ui.set_device_page((ui.get_device_page()+by).clamp(0,2)),
        "wifi-join" => ui.set_wifi_join_page((ui.get_wifi_join_page()+by).clamp(0,(ui.get_wifi_join_pages()-1).max(0))),
        "wifi-edit" => ui.set_wifi_known_page((ui.get_wifi_known_page()+by).clamp(0,(ui.get_wifi_known_pages()-1).max(0))),
        _ => (),
    }
}

pub fn power_failed(ui:&MainWindow,error:&std::io::Error) {
    notice(ui,"Power off","power",&[&format!("Could not power off: {error}"),"The device is still running. You can try again or use Sleep."]);
}

pub fn restart_failed(ui:&MainWindow,error:&std::io::Error) {
    notice(ui,"Restart","power",&[&format!("Could not restart: {error}"),"The device is still running. You can try again or use Power off."]);
}

#[cfg(test)]
mod tests {
    /// The Energy saving page belongs to timers.rs, and this file must not
    /// write a second answer over the top of it.
    ///
    /// Round 7 turned the timers on. Before it, this file set both rows to
    /// "Not enabled" and printed a notice saying automatic sleep and power
    /// off were not enabled in this build, and the only reason the page was
    /// not wrong twice over is that `timers::attach` runs immediately after
    /// `settings::attach` and publishes over it. That is an ordering nobody
    /// can see, so it is held here: the session calls them in that order,
    /// and this file names none of the three properties.
    #[test]
    fn the_timer_rows_and_the_power_notice_are_the_daemons_and_not_this_files() {
        let source = include_str!("settings.rs").split("#[cfg(test)]").next().unwrap();
        for setter in ["set_sleep_after", "set_power_off_after", "set_power_notice",
                       "set_sleep_options", "set_power_off_options"] {
            assert!(!source.contains(&format!("ui.{setter}(")),
                "settings.rs writes {setter}, which is timers.rs's to publish from power.conf");
        }
        let session = include_str!("../remarkable-session.rs");
        let settings_at = session.find("settings::attach(&ui);").expect("settings::attach");
        let timers_at = session.find("timers::attach(&ui,&root);").expect("timers::attach");
        assert!(settings_at < timers_at,
            "timers::attach has to run after settings::attach, so the daemon has the last word");
    }

    /// Estimated is read from the pack, not written here.
    ///
    /// `ui.set_runtime("Not measured")` lived in this file, and taking it
    /// away on its own would have left the row blank: `runtime_text` asked
    /// only for `time_to_empty_avg` and this pack publishes
    /// `time_to_empty_now`. Round 7 fixed both halves, so this holds the
    /// one that is invisible from the glass - that the literal is gone and
    /// the session publishes the reading instead.
    #[test]
    fn the_battery_runtime_row_is_read_from_the_pack() {
        // Split at the test module: the literal is named below and this
        // file reads itself, so only the code above counts.
        let source = include_str!("settings.rs").split("#[cfg(test)]").next().unwrap();
        assert!(!source.contains("Not measured"),
            "the Estimated row is a literal again");
        assert!(!source.contains("ui.set_runtime("),
            "settings.rs writes the Estimated row, which is the gauge's to answer");
        let session = include_str!("../remarkable-session.rs");
        assert!(session.contains("ui.set_runtime(battery"),
            "the session must publish Estimated from the same find_battery read as the gauge");
    }
}
