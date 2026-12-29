use std::path::Path;
// Explicit reader storage keeps this port separate from the Kobo build.
fn reader_data() -> Option<std::path::PathBuf> {
    libra2_ui::platform::storage::AppRoots::from_env().files_reader_data
}
pub fn recover() -> Result<(),String> {
    if let Some(data)=reader_data() {
        libra2_ui::relocation::recover(&data).map_err(|e|e.to_string())?;
    }
    Ok(())
}
pub fn run<T>(from: &Path,to: &Path,operation: impl FnOnce()->Result<T,String>) -> Result<T,String> {
    match reader_data() {
        Some(data)=>libra2_ui::relocation::run(&data,from,to,operation),
        None=>operation(),
    }
}
