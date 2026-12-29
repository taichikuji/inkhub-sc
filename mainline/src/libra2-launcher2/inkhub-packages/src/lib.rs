//! Signed userspace packages. No partition, bootloader or personal-data writes.
use std::{collections::BTreeSet,fs::{self,File},io::{self,Read,Write},path::{Path,PathBuf},process::Command};
use sha2::{Digest,Sha256};
use serde_json::Value;
pub const PLATFORM:&str="remarkable-1";
fn native_package_target()->io::Result<&'static str> {
    match inkhub_platform::current() {
        Some(profile)=>inkhub_platform::userspace_package_target(profile.id)
            .ok_or_else(||invalid("This device does not use private-tree packages")),
        // Preserve the existing offline ARMv7 packaging/verification tools.
        // Live writes are independently guarded by the worker's exact model
        // allowlist. Paper Pure is a known profile, never this fallback.
        None=>Ok(PLATFORM),
    }
}
pub const MAX_BYTES:u64=768*1024*1024;
pub const MAX_FILES:usize=8192;
fn hex(bytes:impl AsRef<[u8]>)->String {bytes.as_ref().iter().map(|b|format!("{b:02x}")).collect()}
fn invalid(message:&str)->io::Error {io::Error::new(io::ErrorKind::InvalidData,message)}
#[derive(Clone,Debug)] pub struct Payload {pub path:String,pub size:u64,pub hash:String,pub mode:u32}
#[derive(Clone,Debug)] pub struct Manifest {pub id:String,pub kind:String,pub version:String,pub build:u64,pub name:String,pub description:String,pub category:String,pub files:Vec<Payload>,pub raw:Vec<u8>}
fn word(s:&str)->bool {!s.is_empty() && s.len()<=128 && s.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'-')}
fn relative(s:&str)->bool {!s.is_empty() && s.len()<=240 && !s.starts_with('/') && s.split('/').all(|p|!p.is_empty()&&p!="."&&p!=".."&&p.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_.+".contains(&b)))}
fn text(v:&Value,key:&str,max:usize)->io::Result<String> {
    let s=v[key].as_str().ok_or_else(||invalid("Missing package text"))?;
    if s.is_empty()||s.len()>max||s.chars().any(char::is_control) {return Err(invalid("Invalid package text"));}Ok(s.into())
}
impl Manifest {
    pub fn parse(raw:&[u8])->io::Result<Self> {
        Self::parse_for(raw,native_package_target()?)
    }
    fn parse_for(raw:&[u8],target:&str)->io::Result<Self> {
        if raw.len()>1024*1024 {return Err(invalid("Manifest is too large"));}
        let v:Value=serde_json::from_slice(raw).map_err(|_|invalid("Invalid package manifest"))?;
        if v["schema"]!=1 || v["platform"]!=target {return Err(invalid("This package is not compatible with this device"));}
        let id=text(&v,"id",32)?;let kind=text(&v,"kind",16)?;
        if !word(&id)||!matches!(kind.as_str(),"runtime"|"app") {return Err(invalid("Invalid package identity"));}
        if kind=="runtime" && id!="inkhub" {return Err(invalid("Invalid runtime identity"));}
        let version=text(&v,"version",40)?;
        let build=v["build"].as_u64().filter(|n|*n>0).ok_or_else(||invalid("Missing build number"))?;
        let name=text(&v,"name",80)?;let description=text(&v,"description",300)?;
        let category=v["category"].as_str().unwrap_or("Tools").to_owned();
        if !matches!(category.as_str(),"Tools"|"Games"|"Reading") {return Err(invalid("Invalid app category"));}
        let list=v["files"].as_array().filter(|a|!a.is_empty()&&a.len()<=MAX_FILES).ok_or_else(||invalid("Invalid payload list"))?;
        let mut names=BTreeSet::new();let mut total=0u64;let mut files=Vec::new();
        for f in list {
            let path=text(f,"path",240)?;
            let allowed=if kind=="app" {path.starts_with(&format!("apps/{id}/"))} else {
                ["bin/","app-assets/","fonts/","engine-data/","dictionary/"].iter().any(|p|path.starts_with(p))
                    ||matches!(path.as_str(),"share.conf"|"sync.conf"|"calibre.conf"|"opds.conf"|"build-epoch")
            };
            if !relative(&path)||!allowed||!names.insert(path.clone()) {return Err(invalid("Unsafe or duplicate payload path"));}
            let size=f["size"].as_u64().ok_or_else(||invalid("Missing payload size"))?;
            total=total.checked_add(size).filter(|n|*n<=MAX_BYTES).ok_or_else(||invalid("Package is too large"))?;
            let hash=text(f,"sha256",64)?;
            if hash.len()!=64||!hash.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)) {return Err(invalid("Invalid payload hash"));}
            let mode=f["mode"].as_u64().filter(|m|matches!(m,420|493)).ok_or_else(||invalid("Unsafe payload permissions"))? as u32;
            files.push(Payload {path,size,hash,mode});
        }
        if kind=="app" && !files.iter().any(|f|f.path==format!("apps/{id}/bin/app")&&f.mode==0o755) {return Err(invalid("App executable is missing"));}
        // No payload may be both a regular file and another payload's parent.
        for name in &names {let mut parent=Path::new(name).parent();while let Some(p)=parent {if names.contains(p.to_str().unwrap_or("")) {return Err(invalid("Conflicting payload paths"));}parent=p.parent();}}
        Ok(Self {id,kind,version,build,name,description,category,files,raw:raw.to_vec()})
    }
    pub fn key(&self)->String {format!("{}-{}-{}-{}",self.kind,self.id,self.build,&hex(Sha256::digest(&self.raw))[..16])}
    pub fn summary(&self)->Value {serde_json::json!({"id":self.id,"kind":self.kind,"version":self.version,"build":self.build,"name":self.name,"description":self.description,"category":self.category,"bytes":self.files.iter().map(|f|f.size).sum::<u64>()})}
}
fn read_entry<R:Read>(entry:&mut tar::Entry<R>,limit:u64)->io::Result<Vec<u8>> {
    if !entry.header().entry_type().is_file()||entry.size()>limit {return Err(invalid("Invalid package header"));}
    let mut bytes=Vec::new();entry.take(limit+1).read_to_end(&mut bytes)?;if bytes.len() as u64>limit {return Err(invalid("Package header is too large"));}Ok(bytes)
}
fn entry_name<R:Read>(entry:&tar::Entry<R>)->io::Result<String> {
    std::str::from_utf8(&entry.path_bytes()).map(str::to_owned).map_err(|_|invalid("Invalid archive path"))
}
/// A flat POSIX tar with manifest and signature first. Links and archive
/// extensions are rejected. Files are streamed into a private staging folder.
pub fn stage(package:&Path,destination:&Path,verifier:&Path,keys:&[PathBuf])->io::Result<Manifest> {
    use std::os::unix::fs::{DirBuilderExt,PermissionsExt};
    let source=File::open(package)?;
    if !source.metadata()?.is_file() {return Err(invalid("Not a regular package file"));}
    if source.metadata()?.len()>MAX_BYTES+32*1024*1024 {return Err(invalid("Package archive is too large"));}
    fs::DirBuilder::new().mode(0o700).create(destination)?;
    let result=(|| {
        let mut archive=tar::Archive::new(source);let mut entries=archive.entries()?.raw(true);
        let mut first=entries.next().ok_or_else(||invalid("Missing manifest"))??;
        if entry_name(&first)?!="manifest.json" {return Err(invalid("Manifest must be first"));}
        let raw=read_entry(&mut first,1024*1024)?;drop(first);
        let mut second=entries.next().ok_or_else(||invalid("Missing signature"))??;
        if entry_name(&second)?!="manifest.minisig" {return Err(invalid("Signature must be second"));}
        let signature=read_entry(&mut second,4096)?;drop(second);
        fs::write(destination.join("manifest.json"),&raw)?;fs::write(destination.join("manifest.minisig"),signature)?;
        let verified=keys.iter().any(|key|Command::new(verifier).args(["-Vm"]).arg(destination.join("manifest.json"))
            .arg("-x").arg(destination.join("manifest.minisig")).arg("-p").arg(key)
            .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s|s.success()));
        if !verified {return Err(invalid("Package signature is not trusted"));}
        let manifest=Manifest::parse(&raw)?;
        require_space(destination,manifest.files.iter().map(|f|f.size).sum::<u64>()+16*1024*1024)?;
        let mut seen=BTreeSet::new();
        for entry in entries {
            let mut entry=entry?;let name=entry_name(&entry)?;
            if !entry.header().entry_type().is_file()||!seen.insert(name.clone()) {return Err(invalid("Only unique regular files are allowed"));}
            let payload=manifest.files.iter().find(|f|format!("payload/{}",f.path)==name).ok_or_else(||invalid("Unexpected archive member"))?;
            if entry.size()!=payload.size {return Err(invalid("Payload size does not match"));}
            let path=destination.join("payload").join(&payload.path);fs::create_dir_all(path.parent().unwrap())?;
            let mut file=File::create(&path)?;let mut hash=Sha256::new();let mut bytes=[0;65536];let mut count=0;
            loop {let n=entry.read(&mut bytes)?;if n==0 {break;}count+=n as u64;hash.update(&bytes[..n]);file.write_all(&bytes[..n])?;}
            if count!=payload.size||hex(hash.finalize())!=payload.hash {return Err(invalid("Payload checksum does not match"));}
            file.sync_all()?;fs::set_permissions(path,fs::Permissions::from_mode(payload.mode))?;
        }
        if seen.len()!=manifest.files.len() {return Err(invalid("Package is missing payload files"));}
        Ok(manifest)
    })();
    if result.is_err() {let _=fs::remove_dir_all(destination);}result
}

#[cfg(test)] mod tests {
    use super::*;
    fn manifest(path:&str)->Value {serde_json::json!({"schema":1,"platform":PLATFORM,"id":"inkhub","kind":"runtime","version":"dev-test","build":1,"name":"InkHub","description":"Fixture","files":[{"path":path,"size":3,"sha256":hex(Sha256::digest(b"abc")),"mode":493}]})}
    #[test] fn armv7_and_paper_pure_packages_are_mutually_exclusive() {
        use inkhub_platform::{DeviceId,userspace_package_target};
        for device in [DeviceId::Remarkable1,DeviceId::Remarkable2,DeviceId::RemarkablePaperPure] {
            let target=userspace_package_target(device).unwrap();
            for declared in ["remarkable-1","remarkable-paper-pure","kobo-libra2","remarkable-2","unknown"] {
                let mut value=manifest("bin/remarkable-session");
                value["platform"]=declared.into();
                let raw=serde_json::to_vec(&value).unwrap();
                assert_eq!(Manifest::parse_for(&raw,target).is_ok(),declared==target,"{device:?}: {declared}");
            }
        }
    }
    #[test] fn platform_and_personal_data_boundaries() {
        for path in ["bin/remarkable-session","app-assets/chess/data","fonts/serif.ttf","build-epoch"] {assert!(Manifest::parse(&serde_json::to_vec(&manifest(path)).unwrap()).is_ok());}
        for path in ["../bin/app","/bin/app","books/book.epub","preferences/home.conf","bin/../secret","bin//app","bin/app name","startup/session.sh","bin/app\n"] {assert!(Manifest::parse(&serde_json::to_vec(&manifest(path)).unwrap()).is_err(),"{path}");}
        let mut v=manifest("bin/app");v["platform"]="kobo-libra2".into();assert!(Manifest::parse(&serde_json::to_vec(&v).unwrap()).is_err());
    }
    #[test] fn duplicate_conflicting_paths_and_privilege_bits_are_refused() {
        let mut v=manifest("bin/app");let duplicate=v["files"][0].clone();v["files"].as_array_mut().unwrap().push(duplicate);assert!(Manifest::parse(&serde_json::to_vec(&v).unwrap()).is_err());
        let mut v=manifest("bin/app");v["files"][0]["mode"]=serde_json::json!(0o4755);assert!(Manifest::parse(&serde_json::to_vec(&v).unwrap()).is_err());
        let mut v=manifest("bin/app");let mut child=v["files"][0].clone();child["path"]="bin/app/child".into();v["files"].as_array_mut().unwrap().push(child);assert!(Manifest::parse(&serde_json::to_vec(&v).unwrap()).is_err());
    }
}

fn atomic(path:&Path,bytes:&[u8],mode:u32)->io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::create_dir_all(path.parent().ok_or_else(||invalid("Missing parent"))?)?;
    let temp=path.with_extension(format!("inkhub-new-{}",std::process::id()));
    let result=(||{let mut f=fs::OpenOptions::new().write(true).create_new(true).mode(mode).open(&temp)?;
        f.write_all(bytes)?;f.sync_all()?;fs::rename(&temp,path)?;File::open(path.parent().unwrap())?.sync_all()})();
    if result.is_err() {let _=fs::remove_file(temp);}result
}
fn safe_destination(root:&Path,relative_path:&str)->io::Result<PathBuf> {
    if !relative(relative_path) {return Err(invalid("Unsafe installation path"));}
    let mut path=root.to_path_buf();
    for part in relative_path.split('/') {path.push(part);match fs::symlink_metadata(&path) {
        Ok(meta) if meta.file_type().is_symlink()=>return Err(invalid("Installation path contains a link")),
        Ok(_)=>(),Err(e) if e.kind()==io::ErrorKind::NotFound=>(),Err(e)=>return Err(e),
    }}Ok(path)
}
fn copy_verified(source:&Path,target:&Path,payload:&Payload)->io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    if !fs::symlink_metadata(source)?.is_file() {return Err(invalid("Payload is not a regular file"));}
    fs::create_dir_all(target.parent().unwrap())?;
    let temp=target.with_extension(format!("inkhub-new-{}",std::process::id()));
    let result=(|| {
        let mut src=File::open(source)?;
        if src.metadata()?.len()!=payload.size {return Err(invalid("Staged file changed size"));}
        let mut dst=fs::OpenOptions::new().write(true).create_new(true).mode(payload.mode).open(&temp)?;
        let mut digest=Sha256::new();let mut bytes=[0;65536];let mut count=0u64;
        loop {let n=src.read(&mut bytes)?;if n==0 {break;}count+=n as u64;if count>payload.size {return Err(invalid("Staged file grew"));}digest.update(&bytes[..n]);dst.write_all(&bytes[..n])?;}
        if count!=payload.size||hex(digest.finalize())!=payload.hash {return Err(invalid("Staged file checksum changed"));}
        dst.sync_all()?;fs::rename(&temp,target)?;File::open(target.parent().unwrap())?.sync_all()
    })();if result.is_err() {let _=fs::remove_file(temp);}result
}
/// Prepare backups before changing one live file. The journal remains until
/// the caller has confirmed that the new runtime starts successfully.
pub fn activate(root:&Path,staged:&Path,manifest:&Manifest)->io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let packages=root.join("packages");fs::create_dir_all(&packages)?;
    let journal=packages.join("pending.json");
    if journal.exists() {return Err(invalid("An earlier installation needs recovery"));}
    let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(io::Error::other)?.as_nanos();
    let backup_key=format!("{}-{nonce}",manifest.key());
    let backup=packages.join("backups").join(&backup_key);
    if backup.exists() {return Err(invalid("This build already has a rollback record"));}
    let installed_rel=format!("packages/installed/{}-{}.json",manifest.kind,manifest.id);
    let installed=safe_destination(root,&installed_rel)?;
    if let Ok(bytes)=fs::read(&installed) {let old=Manifest::parse(&bytes)?;if old.build>=manifest.build {return Err(invalid("This build is already installed or older"));}}
    let mut records=Vec::new();
    for name in manifest.files.iter().map(|p|p.path.as_str()).chain(std::iter::once(installed_rel.as_str())) {
        let target=safe_destination(root,name)?;
        let meta=match fs::metadata(&target) {Ok(m)=>Some(m),Err(e) if e.kind()==io::ErrorKind::NotFound=>None,Err(e)=>return Err(e)};
        if meta.as_ref().is_some_and(|m|!m.is_file()) {return Err(invalid("A destination is not a regular file"));}
        records.push(serde_json::json!({"path":name,"existed":meta.is_some(),"mode":meta.map(|m|m.permissions().mode()&0o777).unwrap_or(0o644)}));
    }
    let backup_bytes=records.iter().filter(|r|r["existed"]==true).try_fold(0u64,|n,r| -> io::Result<u64> {Ok(n.saturating_add(fs::metadata(root.join(r["path"].as_str().unwrap()))?.len()))})?;
    require_space(root,backup_bytes.saturating_add(manifest.files.iter().map(|p|p.size).sum::<u64>()).saturating_add(16*1024*1024))?;
    fs::create_dir_all(&backup)?;
    let prepared=(||{
        for record in &records {if record["existed"]==true {
            let name=record["path"].as_str().unwrap();let dest=backup.join(name);fs::create_dir_all(dest.parent().unwrap())?;
            fs::copy(root.join(name),&dest)?;File::open(&dest)?.sync_all()?;
            let mut parent=dest.parent();while let Some(dir)=parent {File::open(dir)?.sync_all()?;if dir==packages {break;}parent=dir.parent();}
        }}
        atomic(&journal,&serde_json::to_vec(&serde_json::json!({"backup":backup_key,"package":manifest.key(),"records":records}))?,0o600)
    })();
    if let Err(error)=prepared {let _=fs::remove_dir_all(&backup);return Err(error);}
    let result=(|| {
        for payload in &manifest.files {let target=safe_destination(root,&payload.path)?;
            copy_verified(&staged.join("payload").join(&payload.path),&target,payload)?;
            sync_parents(target.parent().unwrap(),root)?;
        }
        atomic(&installed,&manifest.raw,0o644)
    })();
    if let Err(error)=result {recover(root)?;return Err(error);}Ok(())
}
/// Idempotent restoration after failure or an interrupted activation.
pub fn recover(root:&Path)->io::Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    let journal=root.join("packages/pending.json");
    let raw=match fs::read(&journal) {Ok(raw)=>raw,Err(e) if e.kind()==io::ErrorKind::NotFound=>return Ok(false),Err(e)=>return Err(e)};
    let value:Value=serde_json::from_slice(&raw).map_err(|_|invalid("Invalid rollback journal"))?;
    let key=value["backup"].as_str().filter(|s|word(s)).ok_or_else(||invalid("Invalid rollback identity"))?;
    let records=value["records"].as_array().ok_or_else(||invalid("Invalid rollback entries"))?;
    for record in records {
        let name=record["path"].as_str().ok_or_else(||invalid("Invalid rollback path"))?;
        let target=safe_destination(root,name)?;
        if record["existed"]==true {
            let source=root.join("packages/backups").join(key).join(name);
            if !fs::symlink_metadata(&source)?.is_file() {return Err(invalid("Rollback file is missing"));}
            // Backups are local trusted files, copied before activation.
            let temp=target.with_extension(format!("inkhub-restore-{}",std::process::id()));
            fs::create_dir_all(target.parent().unwrap())?;fs::copy(&source,&temp)?;
            fs::set_permissions(&temp,fs::Permissions::from_mode(record["mode"].as_u64().unwrap_or(0o644) as u32 & 0o777))?;
            File::open(&temp)?.sync_all()?;fs::rename(temp,&target)?;
        } else {match fs::remove_file(&target) {Ok(())=>(),Err(e) if e.kind()==io::ErrorKind::NotFound=>(),Err(e)=>return Err(e)}}
        if target.parent().unwrap().is_dir() {sync_parents(target.parent().unwrap(),root)?;}
    }
    fs::remove_file(&journal)?;File::open(journal.parent().unwrap())?.sync_all()?;Ok(true)
}
pub fn commit(root:&Path)->io::Result<()> {
    let pending=root.join("packages/pending.json");let previous=root.join("packages/previous.json");
    let value:Value=serde_json::from_slice(&fs::read(&pending)?).map_err(|_|invalid("Invalid commit journal"))?;
    let keep=value["backup"].as_str().filter(|s|word(s)).ok_or_else(||invalid("Invalid commit backup"))?.to_owned();
    fs::rename(pending,previous)?;File::open(root.join("packages"))?.sync_all()?;
    // The transaction is committed. Cache cleanup must never turn that success
    // into a reported installation failure. Keep its rollback copy only.
    if let Ok(entries)=fs::read_dir(root.join("packages/backups")) {
        for entry in entries.flatten() {let name=entry.file_name();let name=name.to_string_lossy();
            if name!=keep && word(&name) && entry.file_type().is_ok_and(|t|t.is_dir()) {let _=fs::remove_dir_all(entry.path());}
        }
    }
    if let Some(key)=value["package"].as_str().filter(|s|word(s)) {let _=fs::remove_dir_all(root.join("packages/staged").join(key));}
    Ok(())
}

#[cfg(test)] mod transaction_tests {
    use super::*;
    fn fixture(tag:&str)->(PathBuf,PathBuf,Manifest) {
        let root=std::env::temp_dir().join(format!("rm-package-{tag}-{}",std::process::id()));let staged=root.join("stage");
        fs::create_dir_all(root.join("bin")).unwrap();fs::create_dir_all(staged.join("payload/bin")).unwrap();
        fs::write(root.join("bin/app"),b"old").unwrap();fs::write(staged.join("payload/bin/app"),b"new").unwrap();
        let raw=serde_json::to_vec(&serde_json::json!({"schema":1,"platform":PLATFORM,"id":"inkhub","kind":"runtime","version":"test","build":1,"name":"InkHub","description":"Fixture","files":[{"path":"bin/app","size":3,"sha256":hex(Sha256::digest(b"new")),"mode":493}]})).unwrap();
        let m=Manifest::parse(&raw).unwrap();(root,staged,m)
    }
    #[test] fn activation_can_be_recovered_and_recovery_is_idempotent() {
        let (root,stage,m)=fixture("recover");activate(&root,&stage,&m).unwrap();assert_eq!(fs::read(root.join("bin/app")).unwrap(),b"new");
        assert!(recover(&root).unwrap());assert!(!recover(&root).unwrap());assert_eq!(fs::read(root.join("bin/app")).unwrap(),b"old");
        assert!(!root.join("packages/installed/runtime-inkhub.json").exists());fs::remove_dir_all(root).unwrap();
    }
    #[test] fn modified_staging_cannot_replace_live_files() {
        let (root,stage,m)=fixture("changed");fs::write(stage.join("payload/bin/app"),b"bad").unwrap();assert!(activate(&root,&stage,&m).is_err());
        assert_eq!(fs::read(root.join("bin/app")).unwrap(),b"old");assert!(!root.join("packages/pending.json").exists());fs::remove_dir_all(root).unwrap();
    }
    #[test] fn failure_after_one_replacement_restores_the_whole_installation() {
        let (root,stage,m)=fixture("partial");
        let mut v:Value=serde_json::from_slice(&m.raw).unwrap();let mut second=v["files"][0].clone();second["path"]="bin/second".into();v["files"].as_array_mut().unwrap().push(second);
        let m=Manifest::parse(&serde_json::to_vec(&v).unwrap()).unwrap();
        fs::write(root.join("bin/second"),b"two").unwrap();fs::create_dir_all(root.join("books")).unwrap();fs::write(root.join("books/personal.epub"),b"personal").unwrap();
        assert!(activate(&root,&stage,&m).is_err());
        assert_eq!(fs::read(root.join("bin/app")).unwrap(),b"old");assert_eq!(fs::read(root.join("bin/second")).unwrap(),b"two");assert_eq!(fs::read(root.join("books/personal.epub")).unwrap(),b"personal");
        fs::write(stage.join("payload/bin/second"),b"new").unwrap();activate(&root,&stage,&m).unwrap();
        fs::create_dir_all(root.join("packages/staged").join(m.key())).unwrap();
        commit(&root).unwrap();
        assert_eq!(fs::read_dir(root.join("packages/backups")).unwrap().count(),1);
        assert!(!root.join("packages/staged").join(m.key()).exists());assert!(!recover(&root).unwrap());assert!(activate(&root,&stage,&m).is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[test] fn linked_destination_is_refused_before_backup() {
        let (root,stage,m)=fixture("link");fs::remove_file(root.join("bin/app")).unwrap();fs::write(root.join("outside"),b"safe").unwrap();std::os::unix::fs::symlink(root.join("outside"),root.join("bin/app")).unwrap();
        assert!(activate(&root,&stage,&m).is_err());assert_eq!(fs::read(root.join("outside")).unwrap(),b"safe");fs::remove_dir_all(root).unwrap();
    }
}

/// Listing reads only the bounded manifest. The UI must say Verify until a
/// trusted signature and every payload have been checked by stage().
pub fn preview(package:&Path)->io::Result<Manifest> {
    let file=File::open(package)?;if !file.metadata()?.is_file() {return Err(invalid("Not a package file"));}
    let mut archive=tar::Archive::new(file);let mut entries=archive.entries()?.raw(true);
    let mut entry=entries.next().ok_or_else(||invalid("Missing manifest"))??;
    if entry_name(&entry)?!="manifest.json" {return Err(invalid("Manifest must be first"));}
    Manifest::parse(&read_entry(&mut entry,1024*1024)?)
}

fn require_space(path:&Path,needed:u64)->io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let path=std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|_|invalid("Invalid storage path"))?;
    let mut stat=std::mem::MaybeUninit::<libc::statvfs>::uninit();
    if unsafe {libc::statvfs(path.as_ptr(),stat.as_mut_ptr())}!=0 {return Err(io::Error::last_os_error());}
    let stat=unsafe {stat.assume_init()};
    if (stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64)<needed {return Err(io::Error::other("Not enough free storage for installation and recovery"));}Ok(())
}

fn sync_parents(mut directory:&Path,root:&Path)->io::Result<()> {
    loop {
        File::open(directory)?.sync_all()?;
        if directory==root {return Ok(());}
        directory=directory.parent().filter(|p|p.starts_with(root)).ok_or_else(||invalid("Installation escaped its root"))?;
    }
}
