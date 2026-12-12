//! Player side: the voice connection, the microphone, and wiring the plugin port to it.
//!
//! Callbacks: connected [peerId], connect_failed [reason], disconnected [reason].

use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use acre2_voice_client::audio::{
    ActivationConfig, ActivationMode, AgcConfig, MicMonitor, NoiseConfig, Outgoing, SessionConfig,
    SessionEvent, VoiceSession, list_devices, DIRECT_TX,
};
use acre2_voice_client::{Client, parse_fingerprint};
use acre2_voice_codec::VoiceQuality;
use acre2_voice_proto::{ChannelKey, ServerMsg, Target, Token};

use crate::callback::{emit, q};
use crate::plugin::{self, Action, Broadcast, TxMeta, commands};
use crate::runtime;

/// Everyone receives everyone's voice, as in a TeamSpeak channel; each player's renderer decides
/// what is audible.
const CHANNEL: &str = "tfar";

#[derive(Debug)]
struct Wanted {
    activation: ActivationConfig,
    noise: NoiseConfig,
    quality: VoiceQuality,
    agc: AgcConfig,
    input: Option<String>,
    output: Option<String>,
    ptt: bool,
    forced: bool,
    muted: bool,
    identity: Option<(String, i32)>,
}

struct State {
    session: Option<Arc<VoiceSession>>,
    connecting: bool,
    generation: u64,
    wanted: Wanted,
    address: String,
    last_error: String,
    monitor: Option<MicMonitor>,
    last_stats: Option<(Instant, acre2_voice_client::ConnectionStats)>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| {
    Mutex::new(State {
        session: None,
        connecting: false,
        generation: 0,
        wanted: Wanted {
            activation: ActivationConfig::default(),
            noise: NoiseConfig::ON,
            quality: VoiceQuality::default(),
            agc: AgcConfig::default(),
            input: None,
            output: None,
            ptt: false,
            forced: false,
            muted: false,
            identity: None,
        },
        address: String::new(),
        last_error: String::new(),
        monitor: None,
        last_stats: None,
    })
});

fn st() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn direct_outgoing(identity: &(String, i32)) -> Outgoing {
    Outgoing {
        targets: vec![Target::Channel(ChannelKey::new(CHANNEL).expect("valid key"))],
        metadata: TxMeta {
            nick: identity.0.clone(),
            volume: identity.1,
        }
        .encode(),
    }
}

impl State {
    fn apply(&self) {
        let Some(s) = &self.session else { return };
        {
            let mut t = s.transmitter();
            t.set_exclusive(false);
            t.set_activation(self.wanted.activation);
            t.set_noise(self.wanted.noise);
            t.set_agc(self.wanted.agc);
            let _ = t.set_quality(self.wanted.quality);
            t.set_direct_ptt(self.wanted.ptt || self.wanted.forced);
            t.set_muted(self.wanted.muted);
            t.set_loopback(DIRECT_TX, true);
            t.set_direct(self.wanted.identity.as_ref().map(direct_outgoing));
        }
        let _ = s
            .client()
            .set_subscriptions(vec![ChannelKey::new(CHANNEL).expect("valid key")]);
    }

    fn take_session(&mut self) -> Option<Arc<VoiceSession>> {
        self.generation += 1;
        self.connecting = false;
        plugin::PLUGIN.my_peer.store(0, std::sync::atomic::Ordering::Relaxed);
        self.session.take()
    }
}

/// Runs the plugin's actions on the network side. Never call with the plugin state locked.
pub fn apply(actions: Vec<Action>) {
    if actions.is_empty() {
        return;
    }
    let mut s = st();
    for a in actions {
        match a {
            Action::Broadcast(b) => {
                if let Some(sess) = &s.session {
                    let _ = sess.client().broadcast(b.encode());
                }
            }
            Action::ForceVoice(on) => {
                s.wanted.forced = on;
                if let Some(sess) = &s.session {
                    sess.transmitter().set_direct_ptt(s.wanted.ptt || on);
                }
            }
            Action::Identity { nick, volume } => {
                let id = (nick, volume);
                if let Some(sess) = &s.session {
                    sess.transmitter().set_direct(Some(direct_outgoing(&id)));
                }
                s.wanted.identity = Some(id);
            }
        }
    }
}

fn presence() -> Option<Broadcast> {
    let p = plugin::state();
    (!p.my_nick.is_empty()).then(|| Broadcast::Presence {
        nick: p.my_nick.clone(),
        volume: p.my_voice_volume,
    })
}

/// The background tick: delayed tangent releases, game timeout, presence announcements.
pub fn start_ticker() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::thread::Builder::new()
            .name("tfar-voice-tick".into())
            .spawn(|| {
                let mut last_presence = Instant::now() - Duration::from_secs(60);
                loop {
                    std::thread::sleep(Duration::from_millis(10));
                    let mut actions = Vec::new();
                    commands::tick(&mut actions);
                    if last_presence.elapsed() > Duration::from_secs(3) {
                        last_presence = Instant::now();
                        if let Some(b) = presence() {
                            actions.push(Action::Broadcast(b));
                        }
                    }
                    apply(actions);
                }
            })
            .expect("spawning tick thread");
    });
}

/// voice:connect [address, token, fingerprint]
pub fn connect(address: String, token: String, fingerprint: String) -> Result<String, String> {
    let token = Token::from_hex(&token).ok_or("invalid token")?;
    let fingerprint = parse_fingerprint(&fingerprint).ok_or("invalid fingerprint")?;
    let (old, generation, config) = {
        let mut s = st();
        if s.connecting {
            return Ok("connecting".into());
        }
        let old = s.take_session();
        s.connecting = true;
        s.address.clone_from(&address);
        let config = SessionConfig {
            activation: s.wanted.activation,
            input_device: s.wanted.input.clone(),
            output_device: s.wanted.output.clone(),
            ..SessionConfig::default()
        };
        (old, s.generation, config)
    };
    drop(old);
    start_ticker();
    runtime::get().spawn(async move {
        let result = async {
            let (client, events) = Client::connect(&address, fingerprint, token)
                .await
                .map_err(|e| e.to_string())?;
            let peer = client.peer_id();
            let (session, events) = VoiceSession::start(
                client,
                events,
                config,
                Box::new(plugin::render::TfarRenderer::new()),
            )
            .map_err(|e| e.to_string())?;
            Ok::<_, String>((peer, session, events))
        }
        .await;
        let mut s = st();
        if s.generation != generation {
            return;
        }
        s.connecting = false;
        match result {
            Ok((peer, session, events)) => {
                tracing::info!(%peer, %address, "connected to voice server");
                plugin::PLUGIN.my_peer.store(peer.0, std::sync::atomic::Ordering::Relaxed);
                s.session = Some(Arc::new(session));
                s.last_error.clear();
                s.last_stats = None;
                if s.wanted.identity.is_none() {
                    let p = plugin::state();
                    if !p.my_nick.is_empty() {
                        s.wanted.identity = Some((p.my_nick.clone(), p.my_voice_volume));
                    }
                }
                s.apply();
                drop(s);
                if let Some(b) = presence() {
                    apply(vec![Action::Broadcast(b)]);
                }
                std::thread::Builder::new()
                    .name("tfar-voice-events".into())
                    .spawn(move || pump(&events, generation))
                    .expect("spawning event thread");
                emit("connected", &format!("[{}]", peer.0));
            }
            Err(e) => {
                tracing::warn!(error = %e, %address, "could not connect to voice server");
                s.last_error.clone_from(&e);
                drop(s);
                emit("connect_failed", &format!("[{}]", q(&e)));
            }
        }
    });
    Ok("ok".into())
}

fn pump(events: &std::sync::mpsc::Receiver<SessionEvent>, generation: u64) {
    for ev in events {
        if st().generation != generation {
            return;
        }
        let me = plugin::my_peer();
        match ev {
            SessionEvent::Server(ServerMsg::TransmissionStarted { speaker, metadata, .. }) => {
                if Some(speaker) != me {
                    commands::remote_talk(speaker, TxMeta::decode(&metadata), true);
                }
            }
            SessionEvent::Server(ServerMsg::TransmissionEnded { speaker, .. }) => {
                if Some(speaker) != me {
                    commands::remote_talk(speaker, None, false);
                }
            }
            SessionEvent::Server(ServerMsg::Broadcast { speaker, data, .. }) => {
                if let Some(b) = Broadcast::decode(&data) {
                    commands::remote(speaker, b);
                }
            }
            SessionEvent::Server(ServerMsg::Error { message }) => {
                tracing::warn!(%message, "voice server refused a request");
            }
            SessionEvent::Server(_) => {}
            SessionEvent::Transmitting { tx, active } => {
                if tx == DIRECT_TX {
                    commands::local_talk(active);
                }
            }
            SessionEvent::Device(d) => tracing::info!(?d, "audio device"),
            SessionEvent::Closed { reason } => {
                let old = {
                    let mut s = st();
                    s.last_error.clone_from(&reason);
                    s.take_session()
                };
                drop(old);
                commands::local_talk(false);
                tracing::info!(%reason, "disconnected from voice server");
                emit("disconnected", &format!("[{}]", q(&reason)));
                return;
            }
        }
    }
}

/// voice:disconnect
pub fn disconnect() -> String {
    let old = st().take_session();
    drop(old);
    "ok".into()
}

/// voice:status -> "connected" | "connecting" | "disconnected"
pub fn status() -> String {
    let s = st();
    match (&s.session, s.connecting) {
        (Some(_), _) => "connected",
        (None, true) => "connecting",
        _ => "disconnected",
    }
    .into()
}

/// voice:stats -> [state, address, rttMs, lossOutPct, lossInPct, kbitIn, kbitOut, playing, lastError]
pub fn stats() -> String {
    let mut s = st();
    let state = status_of(&s);
    let Some(session) = s.session.clone() else {
        return format!("[{},{},0,0,0,0,0,0,{}]", q(state), q(&s.address), q(&s.last_error));
    };
    let now = Instant::now();
    let c = session.client().stats();
    let (kin, kout) = match s.last_stats {
        Some((then, prev)) => {
            let secs = now.duration_since(then).as_secs_f64().max(0.001);
            (
                c.rx_bytes.saturating_sub(prev.rx_bytes) as f64 * 8.0 / 1000.0 / secs,
                c.tx_bytes.saturating_sub(prev.tx_bytes) as f64 * 8.0 / 1000.0 / secs,
            )
        }
        None => (0.0, 0.0),
    };
    s.last_stats = Some((now, c));
    let lost_out = if c.sent_packets == 0 { 0.0 } else { c.lost_packets as f64 / c.sent_packets as f64 * 100.0 };
    let (lost_in, playing) = {
        let m = session.mixer();
        (m.totals().loss() * 100.0, m.playing())
    };
    format!(
        "[{},{},{:.1},{:.2},{:.2},{:.1},{:.1},{},{}]",
        q(state),
        q(&s.address),
        c.rtt.as_secs_f64() * 1000.0,
        lost_out,
        lost_in,
        kin,
        kout,
        playing,
        q("")
    )
}

fn status_of(s: &State) -> &'static str {
    match (&s.session, s.connecting) {
        (Some(_), _) => "connected",
        (None, true) => "connecting",
        _ => "disconnected",
    }
}

/// vox:settings ["vad"|"ptt", openDb, closeDb]
pub fn vox_settings(mode: String, open_db: f32, close_db: f32) -> Result<String, String> {
    let mode = match mode.as_str() {
        "vad" => ActivationMode::Voice,
        "ptt" => ActivationMode::PushToTalk,
        o => return Err(format!("unknown mode {o}")),
    };
    let mut s = st();
    s.wanted.activation = ActivationConfig {
        mode,
        open_db,
        close_db: close_db.min(open_db),
        ..s.wanted.activation
    };
    if let Some(sess) = &s.session {
        sess.transmitter().set_activation(s.wanted.activation);
    }
    Ok("ok".into())
}

/// vox:ptt [pressed] (direct speech key)
pub fn vox_ptt(pressed: bool) -> String {
    let mut s = st();
    s.wanted.ptt = pressed;
    if let Some(sess) = &s.session {
        sess.transmitter().set_direct_ptt(pressed || s.wanted.forced);
    }
    "ok".into()
}

/// vox:mute [muted]
pub fn vox_mute(muted: bool) -> String {
    let mut s = st();
    s.wanted.muted = muted;
    if let Some(sess) = &s.session {
        sess.transmitter().set_muted(muted);
    }
    "ok".into()
}

/// vox:noise [suppress, speechDetection]
pub fn vox_noise(suppress: bool, speech_gate: bool) -> String {
    let noise = NoiseConfig { suppress, speech_gate };
    let mut s = st();
    s.wanted.noise = noise;
    if let Some(sess) = &s.session {
        sess.transmitter().set_noise(noise);
    }
    "ok".into()
}

/// vox:quality [0..3]
pub fn vox_quality(preset: u8) -> Result<String, String> {
    let quality = VoiceQuality::from_index(preset).ok_or_else(|| format!("unknown preset {preset}"))?;
    let mut s = st();
    s.wanted.quality = quality;
    if let Some(sess) = &s.session {
        sess.transmitter().set_quality(quality).map_err(|e| e.to_string())?;
    }
    Ok("ok".into())
}

/// vox:agc [enabled, targetDb, maxGainDb]
pub fn vox_agc(enabled: bool, target_db: f32, max_gain_db: f32) -> String {
    let agc = AgcConfig {
        enabled,
        target_db: target_db.clamp(-40.0, -6.0),
        max_gain_db: max_gain_db.clamp(0.0, 30.0),
    };
    let mut s = st();
    s.wanted.agc = agc;
    if let Some(sess) = &s.session {
        sess.transmitter().set_agc(agc);
    }
    "ok".into()
}

/// audio:devices -> [[[id, name], …inputs], [[id, name], …outputs]]
pub fn audio_devices() -> String {
    let d = list_devices();
    let fmt = |v: Vec<acre2_voice_client::audio::AudioDevice>| {
        v.into_iter()
            .map(|d| format!("[{},{}]", q(&d.id), q(&d.name)))
            .collect::<Vec<_>>()
            .join(",")
    };
    format!("[[{}],[{}]]", fmt(d.inputs), fmt(d.outputs))
}

/// audio:select [inputId, outputId] ("" = system default)
pub fn audio_select(input: String, output: String) -> String {
    let mut s = st();
    let ne = |x: String| (!x.is_empty()).then_some(x);
    let (input, output) = (ne(input), ne(output));
    if s.wanted.input == input && s.wanted.output == output {
        return "ok".into();
    }
    s.wanted.input = input;
    s.wanted.output = output;
    if let Some(sess) = &s.session {
        sess.set_devices(s.wanted.input.clone(), s.wanted.output.clone());
    }
    "ok".into()
}

/// audio:level -> mic level dBFS
pub fn audio_level() -> String {
    let s = st();
    let l = match (&s.session, &s.monitor) {
        (Some(sess), _) => sess.mic_level_db(),
        (None, Some(m)) => m.level_db(),
        _ => -100.0,
    };
    format!("{l:.1}")
}

/// audio:monitor [enabled]: mic meter while not connected.
pub fn audio_monitor(enabled: bool) -> String {
    let mut s = st();
    if enabled {
        if s.monitor.is_none() {
            let input = s.wanted.input.clone();
            let noise = s.wanted.noise;
            s.monitor = Some(MicMonitor::start(input, Arc::new(|_| {}), noise));
        }
    } else {
        let old = s.monitor.take();
        drop(s);
        drop(old);
    }
    "ok".into()
}
