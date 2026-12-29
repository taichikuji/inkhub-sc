//! Headless proof: history is hidden and current events replace one line.
use slint::{ComponentHandle, ModelRc, VecModel};
use slint::platform::{Platform, WindowAdapter};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use std::rc::Rc;
struct Headless(Rc<MinimalSoftwareWindow>);
impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> { Ok(self.0.clone()) }
}
fn render(w: &MinimalSoftwareWindow, pixels: &mut [Rgb565Pixel]) {
    for _ in 0..2 {
        slint::platform::update_timers_and_animations();
        w.request_redraw();
        w.draw_if_needed(|r| { r.render(pixels, 1264); });
    }
}
fn main() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(Headless(window.clone()))).unwrap();
    let ui = libra2_launcher::MainWindow::new().unwrap();
    ui.set_screen("update".into());
    ui.set_update_headline("Build 1124 is ready to download.".into());
    ui.set_update_can_download(true);
    ui.set_update_checked("Last checked 20 September 2026 at 18:30.".into());
    ui.set_update_notes(ModelRc::new(VecModel::from((0..24).map(|i|
        format!("Release note {}. Long release notes must stay inside the scrolling panel, with the update action always visible and reachable.", i+1).into()
    ).collect::<Vec<slint::SharedString>>())));
    ui.show().unwrap();
    window.set_size(slint::PhysicalSize::new(1264, 1680));
    let mut pixels = vec![Rgb565Pixel(0xffff); 1264*1680];
    render(&window, &mut pixels);
    assert!(pixels[1258*1264..1288*1264].iter().all(|p| p.0 == 0xffff),
            "Last checked must leave a clear gap below the 96px action button");
    let before: Vec<u16> = pixels.iter().map(|p| p.0).collect();
    ui.set_update_notes(ModelRc::new(VecModel::from(vec!["Completely different notes".into()])));
    ui.set_update_lines(ModelRc::new(VecModel::from(vec!["Old diagnostic history".into()])));
    render(&window, &mut pixels);
    assert!(pixels.iter().zip(&before).all(|(a,b)| a.0 == *b), "History must not appear on the screen");
    ui.set_update_busy(true);
    ui.set_update_stage("DOWNLOADING INKHUB".into());
    ui.set_update_percent("42%".into());
    ui.set_update_progress(0.42);
    ui.set_update_lines(ModelRc::new(VecModel::from(vec!["Downloading the update".into()])));
    render(&window, &mut pixels);
    let before: Vec<u16> = pixels.iter().map(|p| p.0).collect();
    ui.set_update_lines(ModelRc::new(VecModel::from(vec!["Hidden older event".into(), "Checking the downloaded files".into()])));
    render(&window, &mut pixels);
    assert!(pixels[620*1264..676*1264].iter().zip(&before[620*1264..676*1264]).any(|(a,b)| a.0 != *b));
    assert!(pixels[750*1264..].iter().zip(&before[750*1264..]).all(|(a,b)| a.0 == *b), "Replacing an event must not move progress or controls");
    let out = std::env::args().nth(1).expect("output PGM path");
    let mut pgm = b"P5\n1264 1680\n255\n".to_vec();
    pgm.extend(pixels.iter().map(|p| (((p.0 >> 11) & 31) as u32 * 255 / 31) as u8));
    std::fs::write(out, pgm).unwrap();
    println!("History hidden; current events replace one line; progress remains pixel-identical.");
}
