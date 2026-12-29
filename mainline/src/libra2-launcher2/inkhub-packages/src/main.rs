//! The session's package worker. All live destinations are fixed to the port.
use std::{fs,io,path::{Path,PathBuf}};
use inkhub_packages::{Manifest,stage};
fn root()->PathBuf {PathBuf::from("/home/root/inkhub-dev")}
fn keys(root:&Path)->Vec<PathBuf> {["primary.pub","reserve.pub"].map(|k|root.join("package-keys").join(k)).into()}
fn main() {if let Err(e)=run() {eprintln!("{e}");std::process::exit(1);}}
fn run()->io::Result<()> {
    let args=std::env::args().collect::<Vec<_>>();let root=root();
    let _guard=if args.get(1).map(String::as_str)!=Some("verify") {
        use std::os::{fd::AsRawFd,unix::fs::OpenOptionsExt};
        model()?;fs::create_dir_all(root.join("packages"))?;
        let file=fs::OpenOptions::new().create(true).write(true).mode(0o600).open(root.join("packages/worker.lock"))?;
        if unsafe {libc::flock(file.as_raw_fd(),libc::LOCK_EX|libc::LOCK_NB)}!=0 {return Err(io::Error::other("Another package operation is running"));}Some(file)
    } else {None};
    match args.get(1).map(String::as_str) {
        Some("verify") if args.len()==6=>{
            // Standalone verification never writes live files or changes trust.
            let m=stage(Path::new(&args[2]),Path::new(&args[3]),Path::new(&args[4]),&[PathBuf::from(&args[5])])?;
            println!("{}",m.summary());
        },
        Some("check") if args.len()==3=>{
            model()?;fs::create_dir_all(root.join("packages/staged"))?;
            // The worker lock excludes every live verifier. Reap only abandoned
            // check folders, never a verified package or an installation record.
            for entry in fs::read_dir(root.join("packages/staged"))?.flatten() {
                let name=entry.file_name();let name=name.to_string_lossy();
                if name.strip_prefix("check-").is_some_and(|s|!s.is_empty()&&s.bytes().all(|b|b.is_ascii_digit())) && entry.file_type()?.is_dir() {fs::remove_dir_all(entry.path())?;}
            }
            let staged=root.join(format!("packages/staged/check-{}",std::process::id()));
            let m=stage(Path::new(&args[2]),&staged,&root.join("bin/minisign"),&keys(&root))?;
            let destination=root.join("packages/staged").join(m.key());
            if destination.exists() {fs::remove_dir_all(&destination)?;}
            fs::rename(&staged,&destination)?;let mut summary=m.summary();summary["staged"]=m.key().into();println!("{summary}");
        },
        Some("recover") if args.len()==2=>{model()?;println!("{}",inkhub_packages::recover(&root)?);},
        Some("activate") if args.len()==3=>{
            model()?;
            if !args[2].bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'-') {return Err(io::Error::other("Invalid package identity"));}
            let staged=root.join("packages/staged").join(&args[2]);
            // Recheck the signature before trusting the staged manifest.
            let verifier=root.join("bin/minisign");
            let verified=keys(&root).iter().any(|key|std::process::Command::new(&verifier).arg("-Vm").arg(staged.join("manifest.json"))
                .arg("-x").arg(staged.join("manifest.minisig")).arg("-p").arg(key)
                .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s|s.success()));
            if !verified {return Err(io::Error::other("Staged signature is not trusted"));}
            let m=Manifest::parse(&fs::read(staged.join("manifest.json"))?)?;
            if m.key()!=args[2] {return Err(io::Error::other("Staged identity changed"));}
            if m.kind=="runtime" && std::process::Command::new("systemctl").args(["is-active","--quiet","inkhub.service"]).status()?.success() {
                return Err(io::Error::other("Stop the InkHub session before applying a runtime update"));
            }
            inkhub_packages::activate(&root,&staged,&m)?;println!("{}",m.summary());
        },
        Some("commit") if args.len()==2=>{model()?;inkhub_packages::commit(&root)?;},
        _=>return Err(io::Error::other("usage: inkhub-packages check FILE | activate ID | commit | recover | verify FILE EMPTY-DIRECTORY VERIFIER PUBLIC-KEY")),
    }Ok(())
}
/// Both the SDK model and the worker's compiled architecture must agree.
/// Sharing an installation layout never makes ARMv7 and aarch64 compatible.
fn accepted_model(name:&[u8],arch:&str)->bool {
    use inkhub_platform::{profile_for_model,DeviceId};
    matches!((profile_for_model(name).map(|p|p.id),arch),
        (Some(DeviceId::Remarkable1|DeviceId::Remarkable2),"arm") |
        (Some(DeviceId::RemarkablePaperPure),"aarch64"))
}
fn model()->io::Result<()> {
    let name=fs::read("/proc/device-tree/model")?;
    if !accepted_model(&name,std::env::consts::ARCH) {return Err(io::Error::other("Package worker does not match this device and architecture"));}Ok(())
}

#[cfg(test)] mod tests {
    use super::accepted_model;
    #[test] fn both_remarkables_run_this_worker() {
        for model in [b"reMarkable 1.0".as_slice(),b"reMarkable 1.0\0",b"reMarkable 2.0",b"reMarkable 2.0\0"] {
            assert!(accepted_model(model,"arm"));
            assert!(!accepted_model(model,"aarch64"));
        }
        for model in [b"reMarkable Tatsu".as_slice(),b"reMarkable Tatsu\0"] {
            assert!(accepted_model(model,"aarch64"));
            assert!(!accepted_model(model,"arm"));
            assert!(!accepted_model(model,"x86_64"));
        }
    }
    #[test] fn nothing_else_does() {
        // One trailing NUL is stripped, not any number of them, and a
        // model whose name merely starts the same way is a different
        // board (inkhub-platform/src/lib.rs reads the node the same way).
        for name in [b"".as_slice(),b"reMarkable 2.0 other",b"reMarkable 2",b"reMarkable 2.0\0\0",
                     b"reMarkable 3.0",b"Kobo Libra 2",b"reMarkable"] {
            for arch in ["arm","aarch64"] {assert!(!accepted_model(name,arch),"{}",String::from_utf8_lossy(name));}
        }
    }
}
