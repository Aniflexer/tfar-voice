//! The voice server hosted inside the Arma server, and the Arma server as its authority
//! (adapted from YARD's host.rs/authority.rs).
//!
//! Callbacks: authority_connected [fingerprint, address], authority_failed [reason],
//! authority_disconnected [reason], token [uid, token, address, fingerprint], token_failed
//! [uid, reason].

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use acre2_voice_client::{Authority, AuthorityEvent, parse_fingerprint};
use acre2_voice_proto::Token;
use acre2_voice_server::{Config, Identity, Server};

use crate::callback::{emit, q};
use crate::runtime;

struct Hosted {
    server: Server,
    port: u16,
    address: String,
}

static SERVER: Mutex<Option<Hosted>> = Mutex::new(None);

#[derive(Default)]
struct AuthState {
    authority: Option<Arc<Authority>>,
    generation: u64,
    client_address: String,
    fingerprint: String,
}

static AUTH: LazyLock<Mutex<AuthState>> = LazyLock::new(Mutex::default);

fn auth() -> std::sync::MutexGuard<'static, AuthState> {
    AUTH.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn with_port(address: &str, port: u16) -> String {
    if address.parse::<SocketAddr>().is_ok() {
        return address.to_string();
    }
    if let Ok(ip) = address.parse::<IpAddr>() {
        return SocketAddr::new(ip, port).to_string();
    }
    match address.rsplit_once(':') {
        Some((_, p)) if p.parse::<u16>().is_ok() => address.to_string(),
        _ => format!("{address}:{port}"),
    }
}

enum Job {
    Start { port: u16, address: String },
    Stop,
}

fn worker() -> &'static std::sync::mpsc::Sender<Job> {
    static WORKER: OnceLock<std::sync::mpsc::Sender<Job>> = OnceLock::new();
    WORKER.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("tfar-voice-host".into())
            .spawn(move || {
                for job in rx {
                    match job {
                        Job::Start { port, address } => {
                            if let Err(e) = run_start(port, &address) {
                                tracing::warn!(error = %e, "could not start the voice server");
                                emit("authority_failed", &format!("[{}]", q(&e)));
                            }
                        }
                        Job::Stop => stop_running(),
                    }
                }
            })
            .expect("spawning the voice host thread");
        tx
    })
}

fn detach() {
    let old = {
        let mut st = auth();
        st.generation += 1;
        st.authority.take()
    };
    drop(old);
}

fn stop_running() {
    detach();
    let old = SERVER.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
    if let Some(old) = old {
        runtime::get().block_on(old.server.shutdown());
        tracing::info!("voice server stopped");
    }
}

fn run_start(port: u16, address: &str) -> Result<(), String> {
    {
        let hosted = SERVER.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(h) = hosted.as_ref()
            && h.server.is_running()
            && h.port == port
            && h.address == address
        {
            let st = auth();
            if st.authority.is_some() {
                tracing::info!("voice server already running, keeping it");
                emit("authority_connected", &format!("[{},{}]", q(&st.fingerprint), q(&st.client_address)));
                return Ok(());
            }
        }
    }
    stop_running();
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).map_err(|e| e.to_string())?;
    let secret = Token(secret).to_hex();
    let identity = Identity::generate().map_err(|e| e.to_string())?;
    let fingerprint = identity.fingerprint_hex();
    let mut config = Config::new(secret.clone());
    config.bind = SocketAddr::from(([0, 0, 0, 0], port));
    let server = {
        let _guard = runtime::get().enter();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match Server::start(config.clone(), &identity) {
                Err(e)
                    if Instant::now() < deadline
                        && e.chain().any(|c| {
                            c.downcast_ref::<std::io::Error>()
                                .is_some_and(|io| io.kind() == std::io::ErrorKind::AddrInUse)
                        }) =>
                {
                    std::thread::sleep(Duration::from_millis(100));
                }
                other => break other,
            }
        }
    }
    .map_err(|e| format!("starting the voice server on UDP {port}: {e:#}"))?;
    let bound = server.local_addr().map_err(|e| e.to_string())?.port();
    let client_address = with_port(address, bound);
    tracing::info!(port = bound, %client_address, "voice server started");
    *SERVER.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Hosted {
        server,
        port,
        address: address.to_string(),
    });
    connect_authority(format!("127.0.0.1:{bound}"), secret, fingerprint, client_address)
}

fn connect_authority(address: String, secret: String, fingerprint: String, client_address: String) -> Result<(), String> {
    let pinned = Some(parse_fingerprint(&fingerprint).ok_or("invalid fingerprint")?);
    let generation = {
        let mut st = auth();
        st.generation += 1;
        st.authority = None;
        st.generation
    };
    runtime::get().spawn(async move {
        match Authority::connect(&address, pinned, &secret).await {
            Ok((authority, mut events)) => {
                let fp = Token(authority.welcome().cert_fingerprint).to_hex();
                {
                    let mut st = auth();
                    if st.generation != generation {
                        return;
                    }
                    st.authority = Some(Arc::new(authority));
                    st.client_address.clone_from(&client_address);
                    st.fingerprint.clone_from(&fp);
                }
                tracing::info!(%client_address, "authority connected to voice server");
                emit("authority_connected", &format!("[{},{}]", q(&fp), q(&client_address)));
                while let Some(ev) = events.recv().await {
                    if auth().generation != generation {
                        return;
                    }
                    match ev {
                        AuthorityEvent::Closed { reason } => {
                            let mut st = auth();
                            if st.generation == generation {
                                st.authority = None;
                                drop(st);
                                emit("authority_disconnected", &format!("[{}]", q(&reason)));
                            }
                            return;
                        }
                        AuthorityEvent::Error { message } => tracing::warn!(%message, "voice server error"),
                        other => tracing::debug!(?other, "authority event"),
                    }
                }
            }
            Err(e) => {
                tracing::warn!(error = %e, "authority could not connect");
                emit("authority_failed", &format!("[{}]", q(&e.to_string())));
            }
        }
    });
    Ok(())
}

/// server:start [port, address]
pub fn start(port: u16, address: String) -> Result<String, String> {
    let port = match runtime::env_var("PORT") {
        Some((name, p)) => p.trim().parse().map_err(|_| format!("{name} is not a port: {p}"))?,
        None => port,
    };
    let address = runtime::env_var("ADDRESS").map_or(address, |(_, a)| a).trim().to_string();
    if address.is_empty() {
        return Err("no voice server address set: players need the server's public IP or hostname (CBA server setting, or TFAR_VOICE_ADDRESS)".into());
    }
    worker().send(Job::Start { port, address }).map_err(|e| e.to_string())?;
    Ok("ok".into())
}

/// server:stop
pub fn stop() -> String {
    detach();
    let _ = worker().send(Job::Stop);
    "ok".into()
}

fn authority() -> Result<Arc<Authority>, String> {
    auth().authority.clone().ok_or_else(|| "not connected to the voice server".to_string())
}

/// authority:token [uid] -> token callback
pub fn token(uid: String) -> Result<String, String> {
    let a = authority()?;
    runtime::get().spawn(async move {
        match a.issue_token(uid.clone()).await {
            Ok(issued) => {
                let (address, fp) = {
                    let st = auth();
                    (st.client_address.clone(), st.fingerprint.clone())
                };
                emit(
                    "token",
                    &format!("[{},{},{},{}]", q(&uid), q(&issued.token.to_hex()), q(&address), q(&fp)),
                );
            }
            Err(e) => emit("token_failed", &format!("[{},{}]", q(&uid), q(&e.to_string()))),
        }
    });
    Ok("ok".into())
}

/// authority:remove [uid]
pub fn remove(uid: String) -> Result<String, String> {
    authority()?.remove_player(uid).map_err(|e| e.to_string())?;
    Ok("ok".into())
}

/// authority:status -> [connected, address]
pub fn status() -> String {
    let st = auth();
    format!("[{},{}]", st.authority.is_some(), q(&st.client_address))
}
