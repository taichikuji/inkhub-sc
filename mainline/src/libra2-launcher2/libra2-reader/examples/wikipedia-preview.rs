//! Real ReaderWindow hit tests for Wikipedia and dictionary controls.
use libra2_reader::{readerui::{ReaderWindow, SenseRow}, wikipedia, view, sheets, select};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::ComponentHandle;
use std::{rc::Rc, cell::RefCell, path::Path, time::{Duration, Instant}};
struct Host { window: Rc<MinimalSoftwareWindow>, start: Instant }
impl Platform for Host {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> { Ok(self.window.clone()) }
    fn duration_since_start(&self) -> Duration { self.start.elapsed() }
    fn cursor_flash_cycle(&self) -> Duration { Duration::ZERO }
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

fn tap(ui: &ReaderWindow, x: f32, y: f32) {
    let position = slint::LogicalPosition::new(x,y);
    ui.window().dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
    ui.window().dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(Host { window: window.clone(), start: Instant::now() }))?;
    window.set_size(slint::PhysicalSize::new(1264,1680));
    let ui = ReaderWindow::new()?;
    let mut v = view::View::new(1264,1680);
    v.dict = Some(view::Lookup { raw_lines: None, width: 0, page: 0, answers: vec![view::Entry {
        dictionary: "English".into(), headword: "person".into(),
        lines: (0..40).map(|i| sheets::Line { text: format!("Sense {i}"), head: false, indent: 0 }).collect(),
    }] });
    v.dict.as_mut().unwrap().answers[0].lines[0].text = "a grammatical category used in the classification of pronouns and possessive determiners".repeat(3);
    view::prepare_dictionary(&ui, &mut v);
    for line in &v.dict.as_ref().unwrap().answers[0].lines {
        ui.set_wiki_probe(line.text.as_str().into());
        assert!(ui.get_wiki_probe_width() <= 1004.0, "dictionary line must fit");
    }
    view::publish(&ui, &v);
    ui.show()?;
    let events = Rc::new(RefCell::new(Vec::<String>::new()));
    let e = events.clone(); ui.on_popup_picked(move |p| e.borrow_mut().push(format!("popup {p}")));
    let e = events.clone(); ui.on_dict_paged(move |p| e.borrow_mut().push(format!("dict {p}")));
    let e = events.clone(); ui.on_wiki_more(move || e.borrow_mut().push("more".into()));
    let e = events.clone(); ui.on_wiki_closed(move || e.borrow_mut().push("close".into()));
    let e = events.clone(); ui.on_wiki_stepped(move |p| e.borrow_mut().push(format!("step {p}")));
    let mut pixels = vec![Rgb565Pixel(0xffff);1264*1680];
    let mut draw = |name: &str| {
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { r.set_repaint_buffer_type(RepaintBufferType::NewBuffer); r.render(&mut pixels,1264); r.render(&mut pixels,1264); r.set_repaint_buffer_type(RepaintBufferType::ReusedBuffer); });
        write_bmp(&Path::new("/out/round32-preview").join(format!("{name}.bmp")), &pixels,1264,1680).unwrap();
    };
    std::fs::create_dir_all("/out/round32-preview")?;
    draw("dictionary");
    tap(&ui,930.0,1609.0);
    assert_eq!(events.borrow_mut().pop().as_deref(),Some("dict 1"));
    v.dict = None;
    v.popup = select::Popup::Search;
    v.mark = Some(select::Mark { text: "Dictionary".into(), anchor: 550,
        rects: vec![libra2_ui::geom::Rect { x:500, y:600, w:100, h:60 }], ..Default::default() });
    view::publish(&ui,&v); draw("search-menu");
    tap(&ui,ui.get_popup_x()+60.0,ui.get_popup_y()+ui.get_popup_h()*0.625);
    assert_eq!(events.borrow_mut().pop().as_deref(),Some("popup 2"));
    v.popup = select::Popup::None; v.mark = None; view::publish(&ui,&v);
    let r = wikipedia::Request::new("Dictionary",false)?;
    let answer = wikipedia::parse(&r,include_bytes!("../fixtures/wikipedia/dictionary-summary.json"))?;
    let lines = wikipedia::wrap(&answer.text,1004.0,|text| { ui.set_wiki_probe(text.into()); ui.get_wiki_probe_width() });
    for line in &lines { ui.set_wiki_probe(line.as_str().into()); assert!(ui.get_wiki_probe_width() <= 1008.0, "line overflows: {line}"); }
    ui.set_wiki_open(true);ui.set_wiki_title(answer.title.into());ui.set_wiki_ready(true);ui.set_wiki_pages(2);
    let mut rows = vec![SenseRow { text: "Dictionary".into(), indent: 0, head: true }];
    rows.extend(lines.into_iter().take(10).map(|text| SenseRow { text: text.into(), indent: 0, head: false }));
    ui.set_wiki_lines(Rc::new(slint::VecModel::from(rows)).into());
    draw("summary");
    tap(&ui,1100.0,849.0); assert_eq!(events.borrow_mut().pop().as_deref(),Some("more"));
    tap(&ui,1190.0,1600.0); assert_eq!(events.borrow_mut().pop().as_deref(),Some("step 1"));
    tap(&ui,600.0,700.0); assert_eq!(events.borrow_mut().pop().as_deref(),Some("close"));
    ui.set_wiki_full(true);draw("article");
    tap(&ui,1190.0,1640.0); assert_eq!(events.borrow_mut().pop().as_deref(),Some("step 1"));
    tap(&ui,1140.0,45.0); assert_eq!(events.borrow_mut().pop().as_deref(),Some("close"));
    drop(draw);
    window.set_size(slint::PhysicalSize::new(1680,1264));
    ui.set_surface_w(1680.0); ui.set_surface_h(1264.0);
    window.request_redraw();
    window.draw_if_needed(|r| { r.set_repaint_buffer_type(RepaintBufferType::NewBuffer); r.render(&mut pixels,1680); });
    tap(&ui,1633.0,800.0);
    assert_eq!(events.borrow_mut().pop().as_deref(),Some("step 1"), "landscape article rail must accept touch");
    println!("Wikipedia and dictionary controls passed; summary lines fit their measured column.");
    Ok(())
}
