//! Rendered checks of Accounts and Sharing and transfer.
//! Run on Max: cargo run --locked -p libra2-launcher --example transfer-preview -- /out/round75/transfer-preview
use libra2_launcher::MainWindow;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::ComponentHandle;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

struct Host {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for Host {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.start.elapsed()
    }

    fn cursor_flash_cycle(&self) -> Duration {
        Duration::ZERO
    }
}

fn write_bmp(path: &Path, pixels: &[Rgb565Pixel], w: usize, h: usize) -> std::io::Result<()> {
    // w * 3 is already aligned to a four-byte BMP row.
    let mut bytes = Vec::with_capacity(54 + w * h * 3);
    bytes.extend_from_slice(b"BM");
    bytes.extend_from_slice(&((54 + w * h * 3) as u32).to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&54u32.to_le_bytes());
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&(w as i32).to_le_bytes());
    bytes.extend_from_slice(&(h as i32).to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&24u16.to_le_bytes());
    bytes.extend_from_slice(&[0; 24]);
    for y in (0..h).rev() {
        for x in 0..w {
            let pixel = pixels[y * w + x].0;
            bytes.extend_from_slice(&[
                ((pixel & 31) * 255 / 31) as u8,
                (((pixel >> 5) & 63) * 255 / 63) as u8,
                (((pixel >> 11) & 31) * 255 / 31) as u8,
            ]);
        }
    }
    std::fs::write(path, bytes)
}


fn tap(ui: &MainWindow, x: f32, y: f32) {
    slint::platform::update_timers_and_animations();
    let position = slint::LogicalPosition::new(x, y);
    ui.window().dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
    ui.window().dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
    slint::platform::update_timers_and_animations();
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out=std::env::args().nth(1).unwrap(); let out=Path::new(&out);
    std::fs::create_dir_all(out)?;
    let window=MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Host {window:window.clone(),start:Instant::now()}))?;
    let ui=MainWindow::new()?;
    window.set_size(slint::PhysicalSize::new(1264,1680));
    {let weak=ui.as_weak(); ui.on_sync_open(move || weak.unwrap().set_screen("sync".into()));}
    {let weak=ui.as_weak(); ui.on_usb_open(move || weak.unwrap().set_screen("usb".into()));}
    {let weak=ui.as_weak(); ui.on_share_open(move || weak.unwrap().set_screen("share".into()));}
    {let weak=ui.as_weak(); ui.on_opds_open(move || { let ui=weak.unwrap();
        ui.set_opds_from(if ui.get_screen()=="transfer" {"transfer"} else {"library"}.into());
        ui.set_screen("get-books".into()); });}
    {let weak=ui.as_weak(); ui.on_opds_back(move || { let ui=weak.unwrap(); ui.set_screen(ui.get_opds_from()); });}
    {let weak=ui.as_weak(); ui.on_update_open(move || weak.unwrap().set_screen("update".into()));}
    {let weak=ui.as_weak(); ui.on_cloud_action(move |_| weak.unwrap().set_screen("cloud".into()));}
    {let weak=ui.as_weak(); ui.on_addapps_open(move || weak.unwrap().set_screen("addapps".into()));}
    {let weak=ui.as_weak(); ui.on_return_open(move || weak.unwrap().set_screen("return".into()));}
    {let weak=ui.as_weak(); ui.on_time_open_zones(move || weak.unwrap().set_screen("time-zone".into()));}
    {let weak=ui.as_weak(); ui.on_time_open_set(move || weak.unwrap().set_screen("time-set".into()));}
    {let weak=ui.as_weak(); ui.on_wifi_join_networks(move || weak.unwrap().set_screen("wifi-join".into()));}
    {let weak=ui.as_weak(); ui.on_wifi_edit_networks(move || weak.unwrap().set_screen("wifi-edit".into()));}
    {let weak=ui.as_weak(); ui.on_wifi_add_network(move || weak.unwrap().set_screen("wifi-login".into()));}
    let share_taps=Rc::new(std::cell::Cell::new(0));
    {let p=share_taps.clone(); ui.on_share_toggled(move || p.set(p.get()+1));}
    let calibre_taps=Rc::new(std::cell::Cell::new(0));
    {let p=calibre_taps.clone(); ui.on_share_calibre_toggled(move || p.set(p.get()+1));}
    ui.set_share_sync_word("Not signed in".into());
    ui.show()?;
    let shoot=|name:&str| -> Result<(),Box<dyn std::error::Error>> {
        let mut pixels=vec![Rgb565Pixel(0xffff);1264*1680];
        for _ in 0..2 {slint::platform::update_timers_and_animations(); window.request_redraw();
            window.draw_if_needed(|r| {r.render(&mut pixels,1264);});}
        write_bmp(&out.join(format!("{name}.bmp")),&pixels,1264,1680)?; Ok(())
    };
    // Every indexed destination must open through the production dispatcher.
    // Callbacks above stand in for asynchronous loaders, not for the dispatcher.
    for setting in libra2_launcher::search::SETTINGS {
        ui.set_screen("search".into());
        libra2_launcher::search::open_setting(&ui, setting.screen);
        let screen = setting.screen.split('#').next().unwrap();
        assert_eq!(ui.get_screen().as_str(), screen, "search {}", setting.label);
    }
    for (query, screen, page) in [("PIN lock", "power", 1),
        ("Screen orientation", "device", 1), ("SSH", "device", 2)] {
        let mut index=libra2_launcher::search::Index::default(); index.add_settings();
        let hits=index.search(query);
        let hit=hits.iter().find(|h| h.label==query).unwrap();
        let libra2_launcher::search::Target::Setting(target)=hit.target else {panic!("setting")};
        libra2_launcher::search::open_setting(&ui,target);
        assert_eq!(ui.get_screen().as_str(),screen);
        assert_eq!(if screen=="power" {ui.get_power_page()} else {ui.get_device_page()},page);
        shoot(&format!("search-{screen}-{page}"))?;
        tap(&ui,100.,200.); assert_eq!(ui.get_screen().as_str(),"settings");
    }
    libra2_launcher::search::open_setting(&ui,"device"); assert_eq!(ui.get_device_page(),0);
    libra2_launcher::search::open_setting(&ui,"power"); assert_eq!(ui.get_power_page(),0);
    libra2_launcher::search::open_setting(&ui,"weather-setup");
    assert_eq!(ui.get_weather_settings_from().as_str(),"appearance");
    tap(&ui,100.,200.); assert_eq!(ui.get_screen().as_str(),"appearance");
    for cloud in [false,true] {
        ui.set_cloud_available(cloud); ui.set_screen("settings".into()); shoot(if cloud {"root-cloud"} else {"root"})?;
        let step=if cloud {96.} else {104.};
        let mut doors=vec!["time","language","wifi","bluetooth","accounts","transfer"];
        if cloud { doors.push("cloud"); }
        doors.extend(["update","power","frontlight","appearance","device","about"]);
        for (i, door) in doors.iter().enumerate() {
            ui.set_screen("settings".into());
            tap(&ui,88.,290.+(i as f32+0.5)*step);
            assert_eq!(ui.get_screen().as_str(),*door,"icon tap {door}");
        }
        ui.set_screen("settings".into());

        tap(&ui,500.,290.+4.5*step); assert_eq!(ui.get_screen().as_str(),"accounts");
        shoot("accounts")?; tap(&ui,600.,442.); assert_eq!(ui.get_screen().as_str(),"sync");
        shoot("sync")?; tap(&ui,100.,200.); assert_eq!(ui.get_screen().as_str(),"accounts");
        tap(&ui,100.,200.); assert_eq!(ui.get_screen().as_str(),"settings");
        tap(&ui,500.,290.+5.5*step); assert_eq!(ui.get_screen().as_str(),"transfer");
        shoot("transfer")?; tap(&ui,600.,442.); assert_eq!(ui.get_screen().as_str(),"usb");
        shoot("usb")?; tap(&ui,100.,200.); assert_eq!(ui.get_screen().as_str(),"transfer");
        tap(&ui,600.,546.); assert_eq!(ui.get_screen().as_str(),"share");
        shoot("share-off")?;
        tap(&ui,600.,442.); tap(&ui,600.,546.);
        tap(&ui,100.,200.); assert_eq!(ui.get_screen().as_str(),"transfer");
        tap(&ui,600.,650.); assert_eq!(ui.get_screen().as_str(),"get-books");
        assert_eq!(ui.get_opds_from().as_str(),"transfer"); shoot("catalogues-settings")?;
        tap(&ui,100.,200.); assert_eq!(ui.get_screen().as_str(),"transfer");
        tap(&ui,100.,200.); assert_eq!(ui.get_screen().as_str(),"settings");
    }
    ui.set_screen("library".into()); ui.invoke_opds_open(); shoot("catalogues-library")?;
    tap(&ui,100.,200.); assert_eq!(ui.get_screen().as_str(),"library");
    assert_eq!(share_taps.get(),2); assert_eq!(calibre_taps.get(),2);
    ui.set_screen("share".into()); ui.set_share_address("http://192.168.4.70/".into());
    ui.set_share_body(slint::ModelRc::new(slint::VecModel::from(vec!["Open this address on your computer to add books.".into(),"Keep both devices on the same Wi-Fi network.".into()])));
    let code=libra2_launcher::qr::encode("http://192.168.4.70/")?;
    ui.set_share_qr(libra2_launcher::qr::image(&code,libra2_launcher::qr::scale_for(&code,396)));
    ui.set_share_has_qr(true); shoot("share-address")?;
    println!("Accounts and transfer root routes, subpage returns, switches and QR layout checked");
    Ok(())
}
