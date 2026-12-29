use crengine::{Engine, ErrorKind};
use std::path::Path;

#[test]
fn raster_without_fonts_matches_engine_and_releases_claim_on_error() {
    let path = std::env::temp_dir().join(format!("inkhub-raster-{}.png", std::process::id()));
    std::fs::write(&path, &[137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,0,0,0,2,0,0,0,2,8,2,0,0,0,253,212,154,115,0,0,0,14,73,68,65,84,120,156,99,96,128,128,255,96,0,0,20,249,5,251,200,10,168,79,0,0,0,0,73,69,78,68,174,66,96,130]).unwrap();
    let raster = Engine::fit_raster(&path, 16, 16).unwrap();
    assert_eq!(raster.len(), 256);
    assert!(raster.iter().any(|&p| p < 32));
    assert!(raster.iter().any(|&p| p > 224));
    assert!(Engine::fit_raster(&path, 0, 16).is_err());
    let fonts = std::env::var("CRE_FONT_DIR").unwrap();
    let data = Path::new(crengine::PREFIX).join("share/crengine-ng");
    let mut engine = Engine::new(Path::new(&fonts), &data).unwrap();
    assert_eq!(engine.fit_image(&path, 16, 16).unwrap(), raster);
    assert_eq!(Engine::fit_raster(&path, 16, 16).unwrap_err().kind(), ErrorKind::Busy);
    drop(engine);
    std::fs::write(&path, b"invalid image").unwrap();
    assert!(Engine::fit_raster(&path, 16, 16).is_err());
    std::fs::write(&path, &[137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,0,0,0,2,0,0,0,2,8,2,0,0,0,253,212,154,115,0,0,0,14,73,68,65,84,120,156,99,96,128,128,255,96,0,0,20,249,5,251,200,10,168,79,0,0,0,0,73,69,78,68,174,66,96,130]).unwrap();
    assert_eq!(Engine::fit_raster(&path, 16, 16).unwrap(), raster);
    std::fs::remove_file(path).unwrap();
}
