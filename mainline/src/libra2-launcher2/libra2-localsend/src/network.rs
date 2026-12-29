use crate::{identity::Identity, storage};
use anyhow::{bail, Context, Result};
use bytes::Bytes;
use localsend::{
    discovery::{
        self, DeviceChannel, DeviceIdentity, DiscoveredDevice, DiscoveryConfig, HttpChannel,
    },
    http::{
        client::LsHttpClientV2,
        dto_v2::PrepareUploadRequestDtoV2,
        server::{
            self,
            common::save::FileUploadTarget,
            v2::{PrepareUploadDecisionV2, ServerEventV2},
            ServerConfigV2,
        },
    },
    model::{discovery::ProtocolType, transfer::FileDto},
    util::interface::InterfaceFilter,
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    net::Ipv4Addr,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{mpsc, oneshot},
};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug, PartialEq)]
pub struct Peer {
    pub name: String,
    pub fingerprint: String,
    pub host: String,
    pub port: u16,
    pub secure: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub ready: bool,
    pub pending: bool,
    pub busy: bool,
    pub message: String,
    pub detail: String,
    pub progress: u32,
    pub activity: u64,
    pub peers: Vec<Peer>,
    pub revision: u64,
}
type Shared = Arc<Mutex<Snapshot>>;
fn update(shared: &Shared, f: impl FnOnce(&mut Snapshot)) {
    let mut s = shared.lock().unwrap();
    f(&mut s);
    s.revision += 1;
}
#[derive(Clone)]
pub struct Config {
    pub bind: Ipv4Addr,
    pub port: u16,
    pub root: PathBuf,
    pub state: PathBuf,
}
pub enum Command {
    Accept,
    Decline,
    Send(PathBuf, Peer),
    Cancel,
    Refresh,
    Stop,
}
pub struct Worker {
    pub tx: mpsc::Sender<Command>,
    shared: Shared,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Worker {
    pub fn start(config: Config) -> Self {
        let shared = Arc::new(Mutex::new(Snapshot {
            message: "Getting LocalSend ready…".into(),
            ..Default::default()
        }));
        let (tx, rx) = mpsc::channel(16);
        let state = shared.clone();
        let thread = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .unwrap();
            if let Err(e) = runtime.block_on(serve(config, rx, state.clone())) {
                update(&state, |s| {
                    s.ready = false;
                    s.busy = false;
                    s.pending = false;
                    s.message = "LocalSend is unavailable".into();
                    s.detail = format!("{e:#}");
                });
            }
            runtime.shutdown_timeout(Duration::from_secs(3));
        });
        Self {
            tx,
            shared,
            thread: Some(thread),
        }
    }
    pub fn snapshot(&self) -> Snapshot {
        self.shared.lock().unwrap().clone()
    }
    pub fn command(&self, c: Command) {
        let _ = self.tx.try_send(c);
    }
    pub fn close(&mut self) {
        let _ = self.tx.blocking_send(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.close();
    }
}
struct Offer {
    id: String,
    files: HashMap<String, FileDto>,
    decision: oneshot::Sender<PrepareUploadDecisionV2>,
    started: Instant,
}

fn offer_detail(files: &HashMap<String, FileDto>, total: u64) -> String {
    let size = if total < 1024 {
        format!("{total} B")
    } else if total < 1024 * 1024 {
        format!("{:.1} KB", total as f64 / 1024.)
    } else {
        format!("{:.1} MB", total as f64 / 1048576.)
    };
    let mut names: Vec<_> = files.values().map(|f| f.file_name.as_str()).collect();
    names.sort_unstable();
    let mut preview = names
        .into_iter()
        .take(3)
        .map(|n| {
            if n.chars().count() > 60 {
                format!("{}…", n.chars().take(59).collect::<String>())
            } else {
                n.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    if files.len() > 3 {
        preview.push_str(&format!("\nAnd {} more", files.len() - 3));
    }
    format!(
        "{} {} · {size}\n{preview}\nSaved in Books / Inbox. Existing files are kept.",
        files.len(),
        if files.len() == 1 { "file" } else { "files" }
    )
}

async fn serve(
    config: Config,
    mut commands: mpsc::Receiver<Command>,
    shared: Shared,
) -> Result<()> {
    let identity = Arc::new(Identity::load_or_generate(
        &config.state,
        "InkHub".into(),
        config.port,
    )?);
    let inbox = config.root.join("Inbox");
    std::fs::create_dir_all(&inbox)?;
    let inbox = inbox.canonicalize()?;
    if !inbox.starts_with(config.root.canonicalize()?) {
        bail!("The Inbox must be on the shared card.");
    }
    let (events_tx, mut events) = mpsc::channel(16);
    let (stop_tx, stop_rx) = oneshot::channel();
    let server = server::start_with_address(
        config.bind,
        config.port,
        Some(identity.tls_config()),
        identity.client_info(),
        None,
        // The stream writer verifies the checksum before atomic publication.
        Some(ServerConfigV2 {
            pin: None,
            verify_checksums: false,
            event_tx: events_tx,
        }),
        None,
        stop_rx,
    )
    .await?;
    let (discovery_stop, discovery_stop_rx) = oneshot::channel();
    let discovery = discovery::start(
        DiscoveryConfig {
            group: localsend::multicast::DEFAULT_MULTICAST_GROUP,
            group_v6: None,
            port: config.port,
            interface_filter: InterfaceFilter {
                whitelist: Some(vec![config.bind.to_string()]),
                blacklist: None,
            },
            device: identity.multicast_device(),
            identity: DeviceIdentity {
                cert_pem: identity.cert_pem.clone(),
                private_key_pem: identity.key_pem.clone(),
            },
            timeout: Duration::from_secs(1),
            event_tx: None,
        },
        discovery_stop_rx,
    )
    .await;
    discovery.announce().await;
    update(&shared, |s| {
        s.ready = true;
        s.message = "Ready to receive".into();
        s.detail =
            "Open LocalSend on the other device, on the same Wi-Fi, and choose InkHub.".into();
    });
    let outgoing = Arc::new(Mutex::new(None::<(String, String)>));
    let mut last_progress = Instant::now();
    let mut seen_progress = 0;
    let mut offer: Option<Offer> = None;
    let mut session = String::new();
    let mut transfer = CancellationToken::new();
    let mut jobs = tokio::task::JoinSet::<Result<String>>::new();
    let mut accepted = 0usize;
    let mut finished = 0usize;
    let mut failed = false;
    let mut interval = tokio::time::interval(Duration::from_secs(2));
    loop {
        tokio::select! {
            cmd=commands.recv()=>match cmd {
                Some(Command::Stop)|None=>break,
                Some(Command::Refresh)=>{discovery.announce().await;},
                Some(Command::Accept)=>if let Some(p)=offer.take(){
                    last_progress=Instant::now();session=p.id;accepted=p.files.len();finished=0;failed=false;transfer=CancellationToken::new();
                    update(&shared,|s|{s.pending=false;s.busy=true;s.message="Receiving files…".into();s.progress=0;});
                    if p.decision.send(PrepareUploadDecisionV2::Accept(p.files.into_keys().collect())).is_err(){update(&shared,|s|{s.busy=false;s.message="The sender is no longer waiting".into();});}
                },
                Some(Command::Decline)=>if let Some(p)=offer.take(){let _=p.decision.send(PrepareUploadDecisionV2::Decline);update(&shared,|s|{s.pending=false;s.message="Transfer declined".into();s.detail.clear();});},
                Some(Command::Cancel)=>{
                    transfer.cancel();let _=server.cancel_v2_session(&session).await;
                    if let Some(p)=offer.take(){let _=p.decision.send(PrepareUploadDecisionV2::Decline);}
                    update(&shared,|s|{s.pending=false;s.busy=false;s.message="Transfer cancelled".into();s.detail="Files already received remain in Books / Inbox.".into();});
                },
                Some(Command::Send(path,peer))=>if !shared.lock().unwrap().busy && offer.is_none() && jobs.is_empty(){
                    let path=match storage::checked_file(&config.root,&path){Ok(path)=>path,Err(e)=>{update(&shared,|s|{s.message="Could not open this file".into();s.detail=e.to_string();});continue;}};
                    *outgoing.lock().unwrap()=None;last_progress=Instant::now();transfer=CancellationToken::new();accepted=1;finished=0;failed=false;
                    update(&shared,|s|{s.busy=true;s.message=format!("Waiting for {}…",peer.name);s.detail="Accept the transfer on the other device.".into();s.progress=0;});
                    jobs.spawn(send(path,peer,identity.clone(),transfer.clone(),shared.clone(),outgoing.clone()));
                },
            },
            event=events.recv()=>match event {
                Some(ServerEventV2::Register{ip,info})=>{
                    if info.fingerprint!=identity.fingerprint {
                        discovery.add_device(DiscoveredDevice {alias:info.alias,version:info.version,device_model:info.device_model,device_type:info.device_type,fingerprint:info.fingerprint,
                            channel:DeviceChannel::Http(HttpChannel{host:ip.to_string(),port:info.port,protocol:info.protocol}),download:info.download}).await;
                    }
                },
                Some(ServerEventV2::PrepareUpload{session_id,info,files,decision_tx,..})=>{
                    let total=files.values().try_fold(0u64,|sum,f|sum.checked_add(f.size));
                    if total.is_some_and(|n|n>storage::available_bytes(&inbox).unwrap_or(0).saturating_sub(1024*1024)) || files.values().any(|f|f.size>u32::MAX as u64){
                        let _=decision_tx.send(PrepareUploadDecisionV2::Decline);
                        if !shared.lock().unwrap().busy{update(&shared,|s|{s.message="There is not enough room for this transfer".into();s.detail="Free some space or send fewer files. Individual files must be smaller than 4 GB.".into();});}
                        continue;
                    }
                    if shared.lock().unwrap().busy || offer.is_some() || !jobs.is_empty() || files.is_empty() || files.len()>1000 || total.is_none() || files.values().any(|f|!storage::valid_name(&f.file_name)) {
                        let _=decision_tx.send(PrepareUploadDecisionV2::Decline);
                        if !shared.lock().unwrap().busy {update(&shared,|s|{s.message="Could not accept this transfer".into();s.detail="Send individual files with ordinary names, up to 1,000 at a time.".into();});}
                    }else{
                        update(&shared,|s|{s.pending=true;s.message=format!("Receive from {}?",info.alias);s.detail=offer_detail(&files,total.unwrap());});
                        offer=Some(Offer{id:session_id,files,decision:decision_tx,started:Instant::now()});
                    }
                },
                Some(ServerEventV2::CancelReceived{ip,session_id})=>{
                    if outgoing.lock().unwrap().as_ref().is_some_and(|(host,id)|host==&ip.to_string()&&id==&session_id){transfer.cancel();update(&shared,|s|{s.busy=false;s.message="The receiver cancelled".into();s.detail.clear();});}
                },
                Some(ServerEventV2::PrepareUploadAborted{session_id})=>if offer.as_ref().is_some_and(|p|p.id==session_id){offer=None;update(&shared,|s|{s.pending=false;s.message="The sender cancelled".into();s.detail.clear();});},
                Some(ServerEventV2::FileUpload{session_id,file,target_tx,..})=>{
                    if session_id!=session || transfer.is_cancelled(){drop(target_tx);continue;}
                    let (binary_tx,binary_rx)=mpsc::channel(2);let (result_tx,result_rx)=oneshot::channel();
                    if target_tx.send(FileUploadTarget::Stream{binary_tx,result_rx}).is_ok(){
                        jobs.spawn(receive(file,inbox.clone(),binary_rx,result_tx,transfer.clone(),shared.clone()));
                    }
                },
                Some(ServerEventV2::SessionEnd{session_id,reason})=>if session_id==session && reason==server::v2::SessionEndReasonV2::Cancelled {
                    transfer.cancel();update(&shared,|s|{s.busy=false;s.message="The sender cancelled".into();});
                },
                Some(ServerEventV2::ListenerFailed{error})=>{transfer.cancel();bail!("Wi-Fi connection interrupted: {error}. Close and reopen LocalSend.");},
                _=>{},
            },
            result=jobs.join_next(),if !jobs.is_empty()=>{
                finished+=1;
                if !transfer.is_cancelled(){match result {
                    Some(Ok(Ok(message)))=>update(&shared,|s|{s.detail=message;if finished>=accepted{s.busy=false;s.message=if failed{"Some files could not be transferred"}else{"Transfer complete"}.into();s.progress=100;}}),
                    _=>{failed=true;let detail=match result{Some(Ok(Err(e)))=>format!("{e:#}"),_=>"Transfer interrupted".into()};update(&shared,|s|{s.message="Transfer failed".into();s.detail=detail;if finished>=accepted{s.busy=false;}});}
                }}
            },
            _=interval.tick()=>{
                let progress=shared.lock().unwrap().activity;
                if progress!=seen_progress{last_progress=Instant::now();seen_progress=progress;}
                if shared.lock().unwrap().busy && last_progress.elapsed()>Duration::from_secs(180){
                    transfer.cancel();let _=server.cancel_v2_session(&session).await;
                    update(&shared,|s|{s.busy=false;s.message="The transfer stopped responding".into();s.detail="Check Wi-Fi on both devices, then try again.".into();});
                }
                let mut peers:Vec<_>=discovery.devices().into_iter().filter_map(|d|{let c=d.device.http()?;Some(Peer{name:d.device.alias.clone(),fingerprint:d.device.fingerprint.clone(),host:c.host.clone(),port:c.port,secure:c.protocol==ProtocolType::Https})}).take(100).collect();
                peers.sort_by(|a,b|a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                if shared.lock().unwrap().peers!=peers{update(&shared,|s|s.peers=peers);}
                if offer.as_ref().is_some_and(|p|p.started.elapsed()>Duration::from_secs(120)){
                    let p=offer.take().unwrap();let _=p.decision.send(PrepareUploadDecisionV2::Decline);update(&shared,|s|{s.pending=false;s.message="Transfer request expired".into();s.detail="Send the files again when you are ready.".into();});
                }
            }
        }
    }
    transfer.cancel();
    if let Some(p) = offer {
        let _ = p.decision.send(PrepareUploadDecisionV2::Decline);
    }
    let _ = discovery_stop.send(());
    let _ = stop_tx.send(());
    let _ = tokio::time::timeout(Duration::from_secs(3), server.wait_stopped()).await;
    finish_cancelled_jobs(&mut jobs, Duration::from_secs(4)).await;
    let _ = tokio::time::timeout(Duration::from_secs(2), discovery.wait_stopped()).await;
    Ok(())
}

async fn finish_cancelled_jobs(jobs: &mut tokio::task::JoinSet<Result<String>>, grace: Duration) {
    // Outgoing uploads need time to tell the peer that their session was cancelled.
    let _ = tokio::time::timeout(grace, async {
        while jobs.join_next().await.is_some() {}
    }).await;
    jobs.abort_all();
    while jobs.join_next().await.is_some() {}
}

async fn receive(
    file: FileDto,
    inbox: PathBuf,
    mut chunks: mpsc::Receiver<Bytes>,
    result: oneshot::Sender<std::result::Result<(), String>>,
    cancel: CancellationToken,
    shared: Shared,
) -> Result<String> {
    let partial = storage::Partial(inbox.join(format!(".inkhub-upload-{}", uuid::Uuid::new_v4())));
    let outcome=async {
        let mut output=tokio::fs::OpenOptions::new().write(true).create_new(true).open(&partial.0).await?;
        let mut size=0u64;let mut digest=file.sha256.as_ref().map(|_|Sha256::new());let mut last=Instant::now();
        loop {
            let chunk=tokio::select!{_ = cancel.cancelled()=>bail!("Cancelled"),chunk=tokio::time::timeout(Duration::from_secs(60),chunks.recv())=>chunk.context("The connection stopped responding")?};
            let Some(chunk)=chunk else{break};
            size=size.checked_add(chunk.len() as u64).context("File size overflow")?;
            if size>file.size {bail!("The sender sent more data than expected");}
            if let Some(digest)=&mut digest{digest.update(&chunk);}output.write_all(&chunk).await?;
            if last.elapsed()>Duration::from_millis(500){update(&shared,|s|{s.progress=(size.saturating_mul(100)/file.size.max(1)).min(99) as u32;s.detail=file.file_name.clone();s.activity+=1;});last=Instant::now();}
        }
        if size!=file.size{bail!("The transfer ended before the whole file arrived");}
        if let Some(expected)=&file.sha256 {let actual=digest.unwrap().finalize().iter().map(|b|format!("{b:02x}")).collect::<String>();if !actual.eq_ignore_ascii_case(expected){bail!("The file checksum did not match");}}
        output.sync_all().await?;drop(output);
        if cancel.is_cancelled(){bail!("Cancelled");}
        let path=storage::publish(&partial.0,&inbox,&file.file_name)?;
        Ok::<_,anyhow::Error>(format!("Saved {} in Books / Inbox",path.file_name().unwrap().to_string_lossy()))
    }.await;
    let _ = result.send(outcome.as_ref().map(|_| ()).map_err(|e| format!("{e:#}")));
    outcome
}
async fn send(
    path: PathBuf,
    peer: Peer,
    identity: Arc<Identity>,
    cancel: CancellationToken,
    shared: Shared,
    outgoing: Arc<Mutex<Option<(String, String)>>>,
) -> Result<String> {
    if !peer.secure {
        bail!("Enable encryption in LocalSend on the other device, then refresh.");
    }
    let file = tokio::fs::File::open(&path).await?;
    let size = file.metadata().await?.len();
    let name = path
        .file_name()
        .context("File has no name")?
        .to_string_lossy()
        .to_string();
    let file_id = uuid::Uuid::new_v4().to_string();
    let metadata = FileDto {
        id: file_id.clone(),
        file_name: name.clone(),
        size,
        file_type: "application/octet-stream".into(),
        sha256: None,
        preview: None,
        metadata: None,
    };
    let client = LsHttpClientV2::try_new(
        &identity.key_pem,
        &identity.cert_pem,
        Some(peer.fingerprint.clone()),
        None,
    )?;
    let response = tokio::time::timeout(
        Duration::from_secs(120),
        client.prepare_upload(
            ProtocolType::Https,
            &peer.host,
            peer.port,
            None,
            PrepareUploadRequestDtoV2 {
                info: identity.register_dto(),
                files: HashMap::from([(file_id.clone(), metadata)]),
            },
            None,
            cancel.clone(),
        ),
    )
    .await
    .context("The other device did not answer. Try again when it is ready.")??;
    let response = response
        .response
        .context("The receiver did not accept this file")?;
    *outgoing.lock().unwrap() = Some((peer.host.clone(), response.session_id.clone()));
    let token = response
        .files
        .get(&file_id)
        .context("The receiver skipped this file")?;
    update(&shared, |s| {
        s.message = format!("Sending to {}…", peer.name);
        s.detail = name.clone();
    });
    let (tx, rx) = mpsc::channel::<std::io::Result<Bytes>>(2);
    let progress = shared.clone();
    let cancelled = cancel.clone();
    let reader = tokio::spawn(async move {
        let mut file = file;
        let mut total = 0u64;
        let mut last = Instant::now();
        loop {
            let mut chunk = vec![0u8; 64 * 1024];
            let result = tokio::select! {_ = cancelled.cancelled()=>break,result=file.read(&mut chunk)=>result};
            match result {
                Ok(0) => break,
                Ok(n) => {
                    total += n as u64;
                    chunk.truncate(n);
                    if tx.send(Ok(Bytes::from(chunk))).await.is_err() {
                        break;
                    }
                    if last.elapsed() > Duration::from_millis(500) {
                        update(&progress, |s| {
                            s.progress = (total.saturating_mul(100) / size.max(1)).min(99) as u32;
                            s.activity += 1;
                        });
                        last = Instant::now();
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(e)).await;
                    break;
                }
            }
        }
    });
    let result = tokio::time::timeout(
        Duration::from_secs(3600),
        client.upload(
            ProtocolType::Https,
            &peer.host,
            peer.port,
            None,
            &response.session_id,
            &file_id,
            token,
            localsend::reqwest::Body::wrap_stream(tokio_stream::wrappers::ReceiverStream::new(rx)),
            cancel.clone(),
        ),
    )
    .await;
    reader.abort();
    let _ = reader.await;
    if !matches!(&result, Ok(Ok(()))) {
        let _ = tokio::time::timeout(
            Duration::from_secs(3),
            client.cancel(
                ProtocolType::Https,
                &peer.host,
                peer.port,
                &response.session_id,
            ),
        )
        .await;
    }
    result.context("Transfer timed out")??;
    Ok(format!("Sent {name} to {}", peer.name))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shutdown_allows_cancel_cleanup_but_bounds_stalled_jobs() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let mut jobs = tokio::task::JoinSet::new();
            let (finished, received) = oneshot::channel();
            jobs.spawn(async move {
                tokio::time::sleep(Duration::from_millis(5)).await;
                let _ = finished.send(());
                Ok(String::new())
            });
            finish_cancelled_jobs(&mut jobs, Duration::from_secs(1)).await;
            assert!(received.await.is_ok(), "cancellation cleanup must finish");
            jobs.spawn(std::future::pending::<Result<String>>());
            tokio::time::timeout(Duration::from_secs(1),
                finish_cancelled_jobs(&mut jobs, Duration::from_millis(10))).await.unwrap();
            assert!(jobs.is_empty());
        });
    }
    #[test]
    fn protocol_requires_consent_and_publishes_only_verified_files() {
        let root =
            std::env::temp_dir().join(format!("inkhub-ls-protocol-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let mut worker = Worker::start(Config {
            bind: Ipv4Addr::LOCALHOST,
            port,
            root: root.clone(),
            state: root.join("identity"),
        });
        for _ in 0..300 {
            if worker.snapshot().ready {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(worker.snapshot().ready, "{:?}", worker.snapshot());
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let peer =
                Identity::load_or_generate(&root.join("peer"), "Test sender".into(), port + 1)
                    .unwrap();
            let client = Arc::new(
                LsHttpClientV2::try_new(
                    &peer.key_pem,
                    &peer.cert_pem,
                    None,
                    Some(Duration::from_secs(5)),
                )
                .unwrap(),
            );
            let registered = client
                .register(ProtocolType::Https, "127.0.0.1", port, peer.register_dto())
                .await
                .unwrap();
            assert_eq!(registered.body.alias, "InkHub");
            let client = Arc::new(
                LsHttpClientV2::try_new(
                    &peer.key_pem,
                    &peer.cert_pem,
                    Some(registered.body.fingerprint),
                    Some(Duration::from_secs(5)),
                )
                .unwrap(),
            );
            for (i, accept, hash, bytes, success) in [
                (0, false, None, b"book".as_slice(), false),
                (1, true, None, b"book".as_slice(), true),
                (2, true, Some("wrong"), b"book".as_slice(), false),
                (3, true, None, b"no".as_slice(), false),
                (4, true, None, b"book".as_slice(), true),
            ] {
                let id = format!("file-{i}");
                let info = peer.register_dto();
                let name = "Book.epub".to_owned();
                let dto = FileDto {
                    id: id.clone(),
                    file_name: name,
                    size: 4,
                    file_type: "application/epub+zip".into(),
                    sha256: hash.map(str::to_owned),
                    preview: None,
                    metadata: None,
                };
                let request = PrepareUploadRequestDtoV2 {
                    info,
                    files: HashMap::from([(id.clone(), dto)]),
                };
                let c = client.clone();
                let task = tokio::spawn(async move {
                    c.prepare_upload(
                        ProtocolType::Https,
                        "127.0.0.1",
                        port,
                        None,
                        request,
                        None,
                        CancellationToken::new(),
                    )
                    .await
                });
                for _ in 0..100 {
                    if worker.snapshot().pending {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                assert!(worker.snapshot().pending);
                assert!(!task.is_finished(), "no consent, no upload token");
                worker.command(if accept {
                    Command::Accept
                } else {
                    Command::Decline
                });
                let session = task.await.unwrap();
                if !accept {
                    assert!(session.is_err());
                    continue;
                }
                let session = session.unwrap().response.unwrap();
                let result = client
                    .upload(
                        ProtocolType::Https,
                        "127.0.0.1",
                        port,
                        None,
                        &session.session_id,
                        &id,
                        &session.files[&id],
                        localsend::reqwest::Body::from(bytes.to_vec()),
                        CancellationToken::new(),
                    )
                    .await;
                assert_eq!(result.is_ok(), success, "{result:?}");
                for _ in 0..100 {
                    if !worker.snapshot().busy {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }
            assert_eq!(
                std::fs::read(root.join("Inbox/Book.epub")).unwrap(),
                b"book"
            );
            assert_eq!(
                std::fs::read(root.join("Inbox/Book (1).epub")).unwrap(),
                b"book"
            );
            assert_eq!(
                std::fs::read_dir(root.join("Inbox")).unwrap().count(),
                2,
                "no partial or failed file is exposed"
            );
            // The explicit Wi-Fi bind must not also answer on another loopback address.
            assert!(client
                .register(ProtocolType::Https, "127.0.0.2", port, peer.register_dto())
                .await
                .is_err());
        });
        let other_root = root.join("other");
        std::fs::create_dir(&other_root).unwrap();
        let other_port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let mut other = Worker::start(Config {
            bind: Ipv4Addr::LOCALHOST,
            port: other_port,
            root: other_root.clone(),
            state: other_root.join("identity"),
        });
        for _ in 0..300 {
            if other.snapshot().ready {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(other.snapshot().ready, "receiver startup: {:?}", other.snapshot());
        let identity =
            Identity::load_or_generate(&other_root.join("identity"), "Receiver".into(), other_port)
                .unwrap();
        let peer = Peer {
            name: "Receiver".into(),
            fingerprint: identity.fingerprint,
            host: "127.0.0.1".into(),
            port: other_port,
            secure: true,
        };
        let payload = vec![0x5a; 1024 * 1024];
        let path = root.join("Outbound.bin");
        std::fs::write(&path, &payload).unwrap();
        worker.command(Command::Send(path.clone(), peer.clone()));
        for _ in 0..200 {
            if other.snapshot().pending {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(other.snapshot().pending);
        other.command(Command::Accept);
        for _ in 0..300 {
            if worker.snapshot().message == "Transfer complete" {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            worker.snapshot().message,
            "Transfer complete",
            "{:?}",
            worker.snapshot()
        );
        assert_eq!(
            std::fs::read(other_root.join("Inbox/Outbound.bin")).unwrap(),
            payload
        );
        worker.command(Command::Send(path, peer));
        for _ in 0..200 {
            if other.snapshot().pending {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(other.snapshot().pending);
        worker.command(Command::Cancel);
        for _ in 0..200 {
            if !other.snapshot().pending {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            !other.snapshot().pending,
            "cancel closes the receiver's consent request"
        );
        other.close();
        worker.close();
        assert!(
            std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok(),
            "closing app releases listener"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}

/// A fixture-only protocol sender for bench verification; never reads user files.
#[cfg(feature = "harness")]
pub fn bench_send(host: &str, folder: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let name = format!("InkHub-test-{}.txt", uuid::Uuid::new_v4());
    let path = folder.join(&name);
    std::fs::write(
        &path,
        "InkHub LocalSend transfer verification.\n".repeat(1024),
    )?;
    let identity = Arc::new(Identity::load_or_generate(
        &folder.join("identity"),
        "InkHub bench".into(),
        53318,
    )?);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let client = LsHttpClientV2::try_new(
            &identity.key_pem,
            &identity.cert_pem,
            None,
            Some(Duration::from_secs(10)),
        )?;
        let peer = client
            .register(ProtocolType::Https, host, 53317, identity.register_dto())
            .await?;
        println!("Offering disposable fixture {name} to {}", peer.body.alias);
        let peer = Peer {
            name: peer.body.alias,
            fingerprint: peer.body.fingerprint,
            host: host.into(),
            port: 53317,
            secure: true,
        };
        let shared = Arc::new(Mutex::new(Snapshot::default()));
        let result = send(
            path,
            peer,
            identity,
            CancellationToken::new(),
            shared,
            Arc::new(Mutex::new(None)),
        )
        .await?;
        println!("{result}");
        Ok(())
    })
}
