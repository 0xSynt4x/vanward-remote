//! heater-runtime: connection management + state machine, shared by every UI
//! shell (desktop/egui, Android). The UI never talks to the vendor cloud
//! directly — it reads a [`Snapshot`] and calls the `act_*` methods.
//!
//! ## Threading
//!
//! * UI thread: holds a [`Handle`], calls `poll()` every frame and the
//!   `act_*` methods on clicks. Nothing here blocks.
//! * Worker thread (started by [`spawn`]): owns the blocking WebSocket and
//!   runs the connect / login / heartbeat loop. Control commands go over
//!   HTTP from the same worker, serialised, so they never interleave.

//! ## Logging
//!
//! Everything worth diagnosing goes to both the `log` crate and the
//! user-facing diagnostic file (`%APPDATA%\heater-remote\log.txt`), via the
//! [`dlog!`] macro. Never pass credentials to it; `diag::scrub` is only a
//! safety net for error strings that embed a URL.

pub mod diag;
pub mod ws;

pub use ws::{read_frame, write_frame};

use heater_core::protocol::{Op, OP_PART_UPDATE, OP_STATUS_PUSH};
use heater_core::{Action, Cloud, Device, HeaterState, Session, TimeOfDay};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Log to both sinks at once. `warn`-level, since it is for failures.
macro_rules! dlog {
    ($($arg:tt)*) => {{
        let msg = format!($($arg)*);
        log::warn!("{msg}");
        diag::log(&msg);
    }};
}

/// Informational (connection milestones) — file only, plus `log` debug.
macro_rules! dinfo {
    ($($arg:tt)*) => {{
        let msg = format!($($arg)*);
        log::info!("{msg}");
        diag::log(&msg);
    }};
}

/// Seconds the vendor app waits between TCP connect and the login frame.
const LOGIN_DELAY: Duration = Duration::from_millis(800);
/// Heartbeat cadence (op 10, every 60 s).
const HEARTBEAT: Duration = Duration::from_secs(60);
/// A socket silent this long is considered dead.
const READ_TIMEOUT: Duration = Duration::from_secs(90);
/// How long an optimistic action may stay unconfirmed before we roll back.
const CONFIRM_WINDOW: Duration = Duration::from_secs(4);
/// Retry cadence when the cloud is unreachable or we are logged out.
const RETRY: Duration = Duration::from_secs(3);

/// Pushed from the worker to the UI whenever something worth redrawing
/// happens. The UI drains this with [`Handle::poll`].
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The heater reported a new state (login reply or status push).
    State(HeaterState),
    /// Connection indicator changed.
    Conn(Conn),
    /// An action we sent was confirmed by the device (`ok`) or failed /
    /// timed out (`message` carries the user-facing reason).
    Done { ok: bool, message: String },
    /// A login attempt finished.
    LoggedIn(Result<DeviceInfo, String>),
}

/// Connection states the UI shows as a small indicator.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Conn {
    #[default]
    Disconnected,
    Connecting,
    Connected,
}

impl Conn {
    pub fn label(self) -> &'static str {
        match self {
            Conn::Disconnected => "已断开",
            Conn::Connecting => "连接中",
            Conn::Connected => "已连接",
        }
    }
}

/// What the settings sheet shows about the bound device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub name: String,
    pub model: String,
    pub online: bool,
}

/// Everything the UI paints.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub conn: Conn,
    pub device: Option<DeviceInfo>,
    /// Last state the heater reported, or — while an action is in flight —
    /// the state we *expect* it to report (optimistic).
    pub state: Option<HeaterState>,
}

#[derive(Debug, Default)]
struct Shared {
    snap: Snapshot,
    /// Id of the action currently in flight, if any.
    inflight: Option<u64>,
}

/// Cheap clone handle to the runtime; the UI keeps one of these.
pub struct Handle {
    shared: Arc<Mutex<Shared>>,
    tx: Sender<Msg>,
    rx: Receiver<Event>,
    next_id: Arc<Mutex<u64>>,
    alive: Arc<AtomicBool>,
    /// Demo handles record every action instead of sending it, so UI
    /// tests can assert exactly how many commands an interaction made.
    recorded: Option<Arc<Mutex<Vec<Action>>>>,
}

impl std::fmt::Debug for Handle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Handle")
            .field("alive", &self.alive.load(Ordering::Acquire))
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
enum Msg {
    Login { mobile: String, password: String },
    Action { id: u64, action: Action },
    Logout,
    Shutdown,
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release);
        let _ = self.tx.send(Msg::Shutdown);
    }
}

impl Handle {
    /// Spawn the worker thread. Returns the UI-side handle.
    pub fn spawn() -> Handle {
        let (tx, rx) = std::sync::mpsc::channel::<Msg>();
        let (ev_tx, ev_rx) = std::sync::mpsc::channel::<Event>();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let alive = Arc::new(AtomicBool::new(true));
        let worker = Worker {
            cloud: Cloud::new().expect("reqwest client"),
            events: ev_tx,
            shared: shared.clone(),
            alive: alive.clone(),
            rx,
            session: None,
            device: None,
            optimistic: None,
        };
        let started = std::thread::Builder::new()
            .name("heater-worker".into())
            .spawn(move || worker.run());
        if started.is_err() {
            alive.store(false, Ordering::Release);
        }
        Handle {
            shared,
            tx,
            rx: ev_rx,
            next_id: Arc::new(Mutex::new(1)),
            alive,
            recorded: None,
        }
    }

    /// A handle that never talks to the cloud: for screenshots and UI
    /// previews. `state` is what the UI shows; `device` names the heater.
    pub fn demo(state: HeaterState, device: Option<DeviceInfo>) -> Handle {
        let (tx, _rx_keepalive) = std::sync::mpsc::channel::<Msg>();
        let (ev_tx, ev_rx) = std::sync::mpsc::channel::<Event>();
        // Nothing is ever sent on `ev_tx`, so `poll()` just drains empty.
        drop(ev_tx);
        let shared = Arc::new(Mutex::new(Shared {
            snap: Snapshot {
                conn: Conn::Connected,
                device,
                state: Some(state),
            },
            inflight: None,
        }));
        Handle {
            shared,
            tx,
            rx: ev_rx,
            next_id: Arc::new(Mutex::new(1)),
            alive: Arc::new(AtomicBool::new(true)),
            recorded: Some(Arc::new(Mutex::new(Vec::new()))),
        }
    }

    /// Actions a demo handle was asked to send, in order (demo only).
    pub fn demo_actions(&self) -> Vec<Action> {
        self.recorded
            .as_ref()
            .map(|r| r.lock().unwrap().clone())
            .unwrap_or_default()
    }

    /// Non-blocking: the current view. Call every frame.
    pub fn snapshot(&self) -> Snapshot {
        self.shared.lock().unwrap().snap.clone()
    }

    /// Drain events since the last call. Non-blocking.
    pub fn poll(&self) -> Vec<Event> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            out.push(ev);
        }
        out
    }

    /// True while the worker thread is alive.
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }

    /// Diagnostic: id of the action in flight, if any (probe / debug only).
    pub fn inflight_debug(&self) -> Option<u64> {
        self.shared.lock().unwrap().inflight
    }

    /// Log in with phone + password. Result arrives as [`Event::LoggedIn`].
    pub fn login(&self, mobile: &str, password: &str) {
        let _ = self.tx.send(Msg::Login {
            mobile: mobile.trim().to_string(),
            password: password.to_string(),
        });
    }

    /// Log out: drops the session, forgets the stored credential, closes the socket.
    pub fn logout(&self) {
        let _ = self.tx.send(Msg::Logout);
    }

    /// Switch the heater on or off.
    pub fn act_power(&self, on: bool) {
        self.send(Action::Power { on });
    }

    /// Set the target temperature (35–75 °C).
    pub fn act_temp(&self, temp: u32) {
        self.send(Action::SetTemp { temp });
    }

    /// Switch to a mode.
    pub fn act_mode(&self, code: u32, temp: u32) {
        // 预约 (256) cannot be entered this way: `switch_mode` clears the
        // slot mask and the device then ignores the mode. Use `act_schedule`.
        if code == heater_core::protocol::q::MODE_APPOINTMENT {
            dlog!("act_mode(256) refused — reservation mode needs act_schedule()");
            return;
        }
        self.send(Action::SwitchMode { code, temp });
    }

    /// Apply a whole reservation setup: which slots are on, their times and
    /// temperatures. The local copy is the source of truth (the device
    /// registers are recycled as a clock outside appointment mode), so this
    /// always re-sends every slot time.
    ///
    /// Exactly **one** command goes out. The old three-step sequence
    /// (mask 0 -> times -> mask) made the heater beep three times and its
    /// intermediate reports bounced the UI mode icon back to 普通. The
    /// sparse-pair format carries everything in one command, ordered
    /// times-first so the slots are still enabled only after their times
    /// land. All slots off is likewise one command back to 普通.
    ///
    /// `temp` is the unified appointment temperature (the device has a
    /// single register for the whole appointment mode).
    pub fn act_schedule(&self, slots: &[(TimeOfDay, bool); 3], temp: u32) {
        let mut mask = 0u32;
        for (k, (_, on)) in slots.iter().enumerate() {
            if *on {
                mask |= 1 << k;
            }
        }
        if mask == 0 {
            self.send(Action::SwitchMode { code: 1, temp: 42 });
            return;
        }
        let times: Vec<(u8, TimeOfDay)> = slots
            .iter()
            .enumerate()
            .map(|(k, (t, _))| (k as u8, *t))
            .collect();
        self.send(Action::Appointment { mask, temp, times });
    }

    fn send(&self, action: Action) {
        if let Some(r) = &self.recorded {
            r.lock().unwrap().push(action.clone());
        }
        let id = {
            let mut g = self.next_id.lock().unwrap();
            let id = *g;
            *g += 1;
            id
        };
        let _ = self.tx.send(Msg::Action { id, action });
    }

    /// Swap the state a demo handle shows (demo only).
    pub fn demo_set(&self, state: HeaterState) {
        self.shared.lock().unwrap().snap.state = Some(state);
    }

    /// Show no state at all (demo only) — e.g. the login page.
    pub fn demo_clear(&self) {
        self.shared.lock().unwrap().snap.state = None;
    }

    /// Override the connection indicator (demo only).
    pub fn demo_set_conn(&self, conn: Conn) {
        self.shared.lock().unwrap().snap.conn = conn;
    }
}

struct Worker {
    cloud: Cloud,
    events: Sender<Event>,
    shared: Arc<Mutex<Shared>>,
    alive: Arc<AtomicBool>,
    rx: Receiver<Msg>,
    session: Option<Session>,
    device: Option<Device>,
    /// Action in flight: id, what we sent, when, and what we hope to see.
    optimistic: Option<(u64, Action, Instant)>,
}

/// A live socket plus when it last spoke.
struct Link {
    sock: tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>,
    device: Device,
    last_rx: Instant,
    last_hb: Instant,
}

impl Worker {
    fn run(mut self) {
        // Launch path: reuse a stored session if there is one.
        match heater_core::store::load() {
            Ok(Some(s)) => self.session = Some(s),
            Ok(None) => {}
            Err(e) => dlog!("stored session unreadable: {e}"),
        }
        loop {
            if !self.alive.load(Ordering::Acquire) {
                return;
            }
            // Handle everything the UI asked for since last time.
            match self.rx.recv_timeout(RETRY) {
                Ok(Msg::Shutdown) => return,
                Ok(msg) => {
                    if !self.on_msg(msg) {
                        return;
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                Err(_) => {}
            }
            let Some(session) = self.session.clone() else {
                // Logged out: idle at "disconnected" until the user logs in.
                self.set_conn(Conn::Disconnected);
                continue;
            };
            self.with_link(&session);
        }
    }

    fn set_conn(&self, conn: Conn) {
        let mut g = self.shared.lock().unwrap();
        if g.snap.conn != conn {
            g.snap.conn = conn;
            drop(g);
            let _ = self.events.send(Event::Conn(conn));
        }
    }

    /// Pull one message off the queue if one is there.
    fn try_msg(&mut self) -> Option<Msg> {
        match self.rx.try_recv() {
            Ok(m) => Some(m),
            Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => None,
        }
    }

    fn on_msg(&mut self, msg: Msg) -> bool {
        match msg {
            Msg::Shutdown => return false,
            Msg::Logout => {
                let _ = heater_core::store::clear();
                self.session = None;
                self.device = None;
                self.optimistic = None;
                let mut g = self.shared.lock().unwrap();
                g.snap = Snapshot::default();
                g.inflight = None;
            }
            Msg::Login { mobile, password } => {
                self.set_conn(Conn::Connecting);
                let r = self
                    .cloud
                    .login(&mobile, &password, "")
                    .and_then(|s| self.pick_device(&s).map(|d| (s, d)));
                match r {
                    Ok((s, d)) => {
                        if let Err(e) = heater_core::store::save(&s) {
                            dlog!("cannot persist session: {e}");
                        }
                        let info = DeviceInfo {
                            name: d.name.clone(),
                            model: d.model.clone(),
                            online: d.online,
                        };
                        self.session = Some(s);
                        self.device = Some(d);
                        self.publish_device(info.clone());
                        let _ = self.events.send(Event::LoggedIn(Ok(info)));
                    }
                    Err(e) => {
                        self.set_conn(Conn::Disconnected);
                        let _ = self.events.send(Event::LoggedIn(Err(friendly(e))));
                    }
                }
            }
            Msg::Action { id, action } => {
                if self.send_action(id, &action) {
                    // `send_action` may have confirmed on the spot (value
                    // unchanged); only track an action still in flight.
                    if self.shared.lock().unwrap().inflight == Some(id) {
                        self.optimistic = Some((id, action, Instant::now()));
                    }
                }
            }
        }
        true
    }

    /// The first bound device. This remote only manages one heater.
    fn pick_device(&self, s: &Session) -> heater_core::Result<Device> {
        let mut list = self.cloud.devices(s)?;
        list.retain(|d| d.online || d.model.starts_with("E60"));
        list.into_iter()
            .next()
            .ok_or_else(|| heater_core::Error::protocol("账号下没有绑定设备"))
    }

    fn publish_device(&self, info: DeviceInfo) {
        self.shared.lock().unwrap().snap.device = Some(info);
    }

    fn publish_state(&self, state: &HeaterState) {
        let mut g = self.shared.lock().unwrap();
        g.snap.state = Some(state.clone());
    }

    /// Send a control command over HTTP. Returns true if the cloud took it.
    fn send_action(&mut self, id: u64, action: &Action) -> bool {
        let Some(session) = self.session.as_ref() else {
            dlog!("action {} dropped: not logged in", action.command().to_wire());
            return false;
        };
        let Some(device) = self.device.as_ref() else {
            dlog!("action {} dropped: no device", action.command().to_wire());
            return false;
        };
        let r = self
            .cloud
            .send_command(session, &device.id, &action.command());
        match r {
            Ok(()) => {
                dinfo!("sent {} -> HTTP 200", action.command().to_wire());
                self.shared.lock().unwrap().inflight = Some(id);
                // Optimistic: paint what we asked for until the device agrees.
                // (Clone first: a lock guard in an `if let` scrutinee lives
                // to the end of the block, and `publish_state` locks again —
                // a self-deadlock on this non-reentrant mutex.)
                let current = self.shared.lock().unwrap().snap.state.clone();
                if let Some(s) = current {
                    // The device only pushes an update when something
                    // actually changes. If the report already matches what
                    // we sent, treat it as confirmed right away instead of
                    // waiting 4 s for a push that will never come.
                    if action_agrees(action, &s) {
                        self.shared.lock().unwrap().inflight = None;
                        let _ = self.events.send(Event::Done { ok: true, message: String::new() });
                    } else {
                        self.publish_state(&apply_optimistic(&s, action));
                    }
                }
                true
            }
            Err(e) => {
                dlog!("sent {} -> FAILED: {e}", action.command().to_wire());
                self.shared.lock().unwrap().inflight = None;
                let _ = self.events.send(Event::Done {
                    ok: false,
                    message: friendly(e),
                });
                false
            }
        }
    }
}

impl Worker {
    /// Open a socket, log in, and pump it until it dies. Returns when the
    /// link is gone (the outer loop reconnects) or the worker is told to stop.
    fn with_link(&mut self, session: &Session) {
        self.set_conn(Conn::Connecting);
        // autoLogin must run right before the socket connects, else `Error 1102`.
        let session = match self.cloud.auto_login(session) {
            Ok(s) => s,
            Err(e) => {
                dlog!("autoLogin failed: {e}");
                self.set_conn(Conn::Disconnected);
                std::thread::sleep(RETRY);
                return;
            }
        };
        let url = self.cloud.ws_url(&session);
        let sock = match connect_with_timeout(&url) {
            Ok(x) => x,
            Err(e) => {
                dlog!("ws connect failed: {e}");
                self.set_conn(Conn::Disconnected);
                std::thread::sleep(RETRY);
                return;
            }
        };
        dinfo!("ws connected ({})", diag::scrub(&url));
        let mut link = match self.device.take() {
            Some(d) => Link {
                sock,
                device: d,
                last_rx: Instant::now(),
                last_hb: Instant::now(),
            },
            None => {
                // No device yet (e.g. the session was restored from storage):
                // fetch the list before the socket so we know what to ask.
                match self.pick_device(&session) {
                    Ok(d) => {
                        let info = DeviceInfo {
                            name: d.name.clone(),
                            model: d.model.clone(),
                            online: d.online,
                        };
                        self.publish_device(info);
                        Link {
                            sock,
                            device: d,
                            last_rx: Instant::now(),
                            last_hb: Instant::now(),
                        }
                    }
                    Err(e) => {
                        dlog!("no device: {e}");
                        self.set_conn(Conn::Disconnected);
                        std::thread::sleep(RETRY);
                        return;
                    }
                }
            }
        };
        self.device = Some(link.device.clone());
        dinfo!("device: {} ({}), online={}", link.device.name, link.device.model, link.device.online);

        // The vendor app waits a moment before the login frame.
        std::thread::sleep(LOGIN_DELAY);
        let login = serde_json::json!({ "Id": session.uuid, "Token": session.token });
        if write_frame(&mut link.sock, Op::Login.as_u8(), &login.to_string()).is_err() {
            dlog!("ws login frame write failed");
            self.set_conn(Conn::Disconnected);
            return;
        }
        dinfo!("ws login frame sent");

        loop {
            if !self.alive.load(Ordering::Acquire) {
                return;
            }
            // 1. UI requests. Drain the whole queue and coalesce first:
            // while one HTTP command was in flight, rapid clicks may have
            // queued several more; only the latest of each kind is worth
            // sending to a heater that beeps at every command.
            let mut batch = Vec::new();
            while let Some(msg) = self.try_msg() {
                batch.push(msg);
            }
            for msg in coalesce_msgs(batch) {
                if !self.on_msg(msg) {
                    return;
                }
            }
            if self.session.is_none() {
                // Logged out while connected.
                self.set_conn(Conn::Disconnected);
                return;
            }
            // 2. In-flight action timed out?
            self.expire_action();
            // 3. Heartbeat.
            if link.last_hb.elapsed() >= HEARTBEAT {
                let _ = write_frame(&mut link.sock, Op::Heartbeat.as_u8(), "{}");
                link.last_hb = Instant::now();
            }
            // 4. Read one frame (100 ms budget).
            match read_frame(&mut link.sock) {
                Ok(Some((op, text))) => {
                    link.last_rx = Instant::now();
                    self.on_frame(op, &text);
                }
                // `read_frame` reports the 100 ms poll timeout as `Ok(None)`:
                // nothing arrived this tick, go round again. (Treating it
                // as EOF tore the socket down every tick.)
                Ok(None) => {}
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => {
                    dlog!("ws read error: {e}");
                    break;
                }
            }
            if link.last_rx.elapsed() > READ_TIMEOUT {
                dlog!("socket silent for {READ_TIMEOUT:?}, reconnecting");
                break;
            }
        }
        self.device = Some(link.device.clone());
        self.set_conn(Conn::Disconnected);
        std::thread::sleep(RETRY);
    }

    fn on_frame(&mut self, op: u8, text: &str) {
        // Every frame is worth a trace while the op map is being confirmed
        // against the real device (first 160 chars; scrubbed).
        diag::log(&format!("ws <- op {op} ({} bytes): {}", text.len(), diag::scrub(&text.chars().take(160).collect::<String>())));
        let v: serde_json::Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                dlog!("ws frame op {op}: not JSON ({e}): {}", diag::scrub(text));
                return;
            }
        };
        let Some(device) = self.device.clone() else {
            dlog!("ws frame op {op} before a device was picked");
            return;
        };
        // op 0 = login reply (carries Devices[]), op 34 = status push (carries
        // Devices[] or a single Device), op 10 = heartbeat echo.
        if op == Op::Login.as_u8() || op == OP_STATUS_PUSH || op == OP_PART_UPDATE {
            let states = extract_states(&v, &device.id);
            if !states.is_empty() {
                if self.shared.lock().unwrap().snap.conn != Conn::Connected {
                    let s = &states[0];
                    dinfo!(
                        "ws login ok: power={} mode={} target={} current={} state={} remain={} fresh={} status={:?}",
                        s.power, s.mode_code, s.target_temp, s.current_temp,
                        s.status.get(heater_core::protocol::reg::STATE).copied().unwrap_or(0),
                        s.water_remain, s.freshness, s.status
                    );
                }
                self.set_conn(Conn::Connected);
                self.on_state(states[0].clone());
            } else if op == Op::Login.as_u8() {
                // Login reply without our device: refused, or an empty list.
                dlog!("ws login reply without our device: {}", diag::scrub(text));
                self.shared.lock().unwrap().snap.state = None;
            } else {
                log::debug!("ws op {op}: no state for {}", device.id);
            }
        }
    }

    fn on_state(&mut self, state: HeaterState) {
        // Confirm the in-flight action if the report agrees with it.
        let inflight = self.shared.lock().unwrap().inflight;
        let mut shown = state.clone();
        if let Some(id) = inflight {
            if let Some((aid, action, _)) = self.optimistic.as_ref() {
                if *aid == id {
                    if action_agrees(action, &state) {
                        self.shared.lock().unwrap().inflight = None;
                        self.optimistic = None;
                        let _ = self.events.send(Event::Done {
                            ok: true,
                            message: String::new(),
                        });
                    } else {
                        // Stale / intermediate report while our command is
                        // in flight: keep the optimistic fields painted
                        // over the fresh report instead of letting it yank
                        // the UI back (e.g. 预约 icon bouncing to 普通).
                        shown = apply_optimistic(&state, action);
                    }
                }
            }
        }
        self.publish_state(&shown);
    }

    fn expire_action(&mut self) {
        let inflight = self.shared.lock().unwrap().inflight;
        let Some(id) = inflight else { return };
        let Some((aid, _, at)) = self.optimistic.as_ref() else {
            return;
        };
        if *aid != id || at.elapsed() < CONFIRM_WINDOW {
            return;
        }
        // Timed out: roll back to the last real report is not possible (we
        // overwrote it with the optimistic one), so just drop the flag and
        // tell the UI. The next report will paint the truth.
        self.shared.lock().unwrap().inflight = None;
        self.optimistic = None;
        let _ = self.events.send(Event::Done {
            ok: false,
            message: "设备未响应".into(),
        });
    }
}

/// Collapse queued commands that a later command makes pointless:
/// only the newest `SetTemp` in the batch is sent, and consecutive
/// power/mode/appointment commands keep only the last (a reservation
/// setup is a single command now, so a re-confirm supersedes the
/// queued one). Everything else passes through untouched, in order.
fn coalesce_msgs(msgs: Vec<Msg>) -> Vec<Msg> {
    let mut out: Vec<Msg> = Vec::new();
    for msg in msgs {
        if let Msg::Action { action, .. } = &msg {
            match action {
                Action::SetTemp { .. } => out.retain(|m| {
                    !matches!(
                        m,
                        Msg::Action {
                            action: Action::SetTemp { .. },
                            ..
                        }
                    )
                }),
                Action::Power { .. }
                    if matches!(
                        out.last(),
                        Some(Msg::Action {
                            action: Action::Power { .. },
                            ..
                        })
                    ) =>
                {
                    out.pop();
                }
                Action::SwitchMode { .. }
                    if matches!(
                        out.last(),
                        Some(Msg::Action {
                            action: Action::SwitchMode { .. },
                            ..
                        })
                    ) =>
                {
                    out.pop();
                }
                Action::Appointment { .. }
                    if matches!(
                        out.last(),
                        Some(Msg::Action {
                            action: Action::Appointment { .. },
                            ..
                        })
                    ) =>
                {
                    out.pop();
                }
                _ => {}
            }
        }
        out.push(msg);
    }
    out
}

/// Does the device's report already reflect `action`?
fn action_agrees(action: &Action, s: &HeaterState) -> bool {
    match action {
        Action::Power { on } => s.power == *on,
        Action::SetTemp { temp } => s.target_temp == *temp,
        Action::SwitchMode { code, temp } => s.mode_code == *code && s.target_temp == *temp,
        Action::Appointment { mask, temp, .. } => {
            s.appointment_active && s.book_mask == *mask && s.target_temp == *temp
        }
        Action::SlotTime { k, time } => s.schedule.slots[*k as usize] == Some(*time),
    }
}

/// Pull our device's `Status[]` out of a login reply or status push.
///
/// Two shapes arrive on the wire:
/// * login reply (op 0): `{"Code":0,"Devices":[{"DeviceId":…,"Status":[…]}]}`
/// * status push  (op 34): `{"Status":[…],"Id":"<deviceId>","MsgId":…}` —
///   `Status` at the top level and the device id in `Id`.
fn extract_states(v: &serde_json::Value, device_id: &str) -> Vec<HeaterState> {
    let mut out = Vec::new();
    let parse = |st: &serde_json::Value| -> Option<HeaterState> {
        let nums: Vec<u32> = st
            .as_array()?
            .iter()
            .filter_map(|x| x.as_u64().map(|n| n as u32).or_else(|| x.as_f64().map(|f| f.round() as u32)))
            .collect();
        (!nums.is_empty()).then(|| HeaterState::from_status(&nums))
    };
    // Push shape: top-level Status, device id in `Id` (accept if absent).
    if let Some(st) = v.get("Status").or_else(|| v.get("status")) {
        let id = v.get("Id").or_else(|| v.get("id")).and_then(|x| x.as_str()).unwrap_or("");
        if id.is_empty() || id == device_id {
            if let Some(s) = parse(st) {
                out.push(s);
            }
        }
        return out;
    }
    let arr = v
        .get("Devices")
        .or_else(|| v.get("devices"))
        .and_then(|d| d.as_array())
        .cloned()
        .unwrap_or_default();
    for d in &arr {
        let id = d
            .get("DeviceId")
            .or_else(|| d.get("deviceId"))
            .and_then(|x| x.as_str())
            .unwrap_or("");
        if id != device_id {
            continue;
        }
        if let Some(s) = d
            .get("Status")
            .or_else(|| d.get("status"))
            .and_then(parse)
        {
            out.push(s);
        }
    }
    out
}

/// `wss://host:2301/ws` with a read timeout on the underlying TCP stream, so
/// the worker can wake up every 100 ms for housekeeping.
type WsStream = tungstenite::stream::MaybeTlsStream<std::net::TcpStream>;

fn connect_with_timeout(url: &str) -> Result<tungstenite::WebSocket<WsStream>, String> {
    // `tungstenite::connect` sets no timeout; build the handshake ourselves
    // so we can set one on the TCP socket before TLS runs over it.
    use std::net::ToSocketAddrs;
    let parsed: tungstenite::http::Uri = url.parse().map_err(|e| format!("bad url {url}: {e}"))?;
    let host = parsed.host().ok_or("no host")?;
    let port = parsed.port_u16().unwrap_or(2301);
    let addr = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("dns {host}: {e}"))?
        .next()
        .ok_or("dns: no address")?;
    let tcp = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(10))
        .map_err(|e| format!("tcp {host}:{port}: {e}"))?;
    // The TLS + HTTP-upgrade handshake reads the server's replies, so it
    // needs a real timeout. (With the 100 ms poll timeout already set, the
    // handshake's first read timed out and every connect failed with
    // os error 10060 — that was the "已断开" bug.)
    tcp.set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| format!("timeout: {e}"))?;
    tcp.set_write_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| format!("timeout: {e}"))?;
    tcp.set_nodelay(true).ok();
    let (stream, _resp) =
        tungstenite::client_tls(url, tcp).map_err(|e| format!("tls/handshake: {e}"))?;
    // Handshake done: now switch to the short poll timeout the worker's
    // loop relies on to wake up for UI messages.
    let sock = match stream.get_ref() {
        tungstenite::stream::MaybeTlsStream::Rustls(s) => Some(&s.sock),
        tungstenite::stream::MaybeTlsStream::Plain(s) => Some(s),
        _ => None,
    };
    if let Some(sock) = sock {
        sock.set_read_timeout(Some(Duration::from_millis(100)))
            .map_err(|e| format!("timeout: {e}"))?;
        sock.set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| format!("timeout: {e}"))?;
    }
    Ok(stream)
}

/// What the heater should report shortly after `action` lands. Only the
/// registers the action touches are changed.
fn apply_optimistic(s: &HeaterState, action: &Action) -> HeaterState {
    let mut n = s.clone();
    match action {
        Action::Power { on } => {
            n.power = *on;
            if !*on {
                n.status[heater_core::protocol::reg::STATE] = 0;
            }
        }
        Action::SetTemp { temp } => {
            n.target_temp = (*temp).clamp(
                heater_core::protocol::TEMP_MIN,
                heater_core::protocol::TEMP_MAX,
            );
            n.power = true;
        }
        Action::SwitchMode { code, temp } => {
            n.power = true;
            n.mode_code = *code;
            n.mode_label = heater_core::protocol::reported_mode(*code).to_string();
            n.appointment_active = false;
            n.book_mask = 0;
            n.target_temp = *temp;
        }
        Action::Appointment { mask, temp, times } => {
            n.power = true;
            n.mode_code = heater_core::protocol::P_MODE_APPOINTMENT_ACTIVE;
            n.mode_label = "预约中".to_string();
            n.appointment_active = true;
            n.book_mask = *mask & 0b111;
            n.target_temp = (*temp).clamp(
                heater_core::protocol::TEMP_MIN,
                heater_core::protocol::TEMP_MAX,
            );
            for (k, t) in times {
                if let Some(slot) = n.schedule.slots.get_mut(*k as usize) {
                    *slot = Some(*t);
                }
            }
        }
        Action::SlotTime { k, time } => {
            if let Some(slot) = n.schedule.slots.get_mut(*k as usize) {
                *slot = Some(*time);
            }
        }
    }
    n
}

/// Turn a core error into a one-line reason the UI can show as a toast.
pub fn friendly(e: heater_core::Error) -> String {
    match e {
        heater_core::Error::Network(_) => "网络不可用".into(),
        heater_core::Error::Api(code, msg) => {
            if msg.contains("密码") || msg.contains("账号") {
                "账号或密码错误".into()
            } else if code == 409 {
                "需要图形验证码，暂不支持".into()
            } else {
                format!("服务器拒绝（{code}）")
            }
        }
        heater_core::Error::Captcha { .. } => "需要图形验证码，暂不支持".into(),
        heater_core::Error::Protocol(m) => format!("协议异常：{m}"),
        heater_core::Error::Storage(m) => format!("凭据存储异常：{m}"),
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// Real op-34 push captured from the heater on 2026-12-24 after a
    /// SetTemp: `Status` is at the top level, the device id is in `Id`, and
    /// the array ends in two floats.
    #[test]
    fn parses_status_push_from_the_real_device() {
        let v = serde_json::json!({
            "Status": [0, 1, 0, 17, 11, 0, 73, 74, 0, 0, 0, 0, 8, 54, 1, 26, 8, 56, 75, 0, 0, 4, 9, 44, 0, 100, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0.000, 0.000],
            "Id": "dev-1",
            "MsgId": "m1"
        });
        let s = extract_states(&v, "dev-1");
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].target_temp, 73);
        assert_eq!(s[0].current_temp, 74);
        assert_eq!(s[0].status.len(), 40);
    }

    /// A push for another device is ignored.
    #[test]
    fn ignores_push_for_other_device() {
        let v = serde_json::json!({ "Status": [0, 1], "Id": "dev-2" });
        assert!(extract_states(&v, "dev-1").is_empty());
    }

    /// Login reply shape: `Devices[]` with `DeviceId` + `Status`.
    #[test]
    fn parses_login_reply() {
        let v = serde_json::json!({ "Code": 0, "Devices": [
            { "DeviceId": "dev-1", "Alias": "x", "Status": [0, 1, 0, 17, 11, 0, 75, 74] },
            { "DeviceId": "dev-2", "Status": [0, 0] }
        ]});
        let s = extract_states(&v, "dev-1");
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].target_temp, 75);
    }

    fn actions_of(msgs: Vec<Msg>) -> Vec<Action> {
        msgs.into_iter()
            .filter_map(|m| match m {
                Msg::Action { action, .. } => Some(action),
                _ => None,
            })
            .collect()
    }

    fn act(id: u64, action: Action) -> Msg {
        Msg::Action { id, action }
    }

    #[test]
    fn coalesce_keeps_only_latest_temp() {
        let out = coalesce_msgs(vec![
            act(1, Action::SetTemp { temp: 51 }),
            act(2, Action::SetTemp { temp: 55 }),
            act(3, Action::SetTemp { temp: 70 }),
        ]);
        assert_eq!(actions_of(out), vec![Action::SetTemp { temp: 70 }]);
    }

    #[test]
    fn coalesce_consecutive_power_and_mode_keep_last() {
        let out = coalesce_msgs(vec![
            act(1, Action::Power { on: true }),
            act(2, Action::Power { on: false }),
            act(3, Action::SwitchMode { code: 1, temp: 42 }),
            act(4, Action::SwitchMode { code: 3, temp: 42 }),
            act(5, Action::SetTemp { temp: 60 }),
        ]);
        assert_eq!(
            actions_of(out),
            vec![
                Action::Power { on: false },
                Action::SwitchMode { code: 3, temp: 42 },
                Action::SetTemp { temp: 60 },
            ]
        );
    }

    #[test]
    fn coalesce_keeps_only_latest_appointment() {
        let stale = Action::Appointment {
            mask: 1,
            temp: 45,
            times: vec![(0, TimeOfDay { hour: 7, minute: 0 })],
        };
        let latest = Action::Appointment {
            mask: 0b111,
            temp: 45,
            times: vec![
                (0, TimeOfDay { hour: 7, minute: 0 }),
                (1, TimeOfDay { hour: 19, minute: 30 }),
                (2, TimeOfDay { hour: 22, minute: 15 }),
            ],
        };
        let out = coalesce_msgs(vec![act(1, stale), act(2, latest.clone())]);
        assert_eq!(actions_of(out), vec![latest]);
    }

    #[test]
    fn act_schedule_sends_exactly_one_command_with_all_times() {
        let h = Handle::demo(HeaterState::from_status(&[0; 40]), None);
        let slots = [
            (TimeOfDay { hour: 7, minute: 0 }, true),
            (TimeOfDay { hour: 19, minute: 30 }, true),
            (TimeOfDay { hour: 22, minute: 15 }, true),
        ];
        h.act_schedule(&slots, 45);
        let actions = h.demo_actions();
        assert_eq!(actions.len(), 1, "one HTTP command = one beep");
        assert_eq!(
            actions[0].command().to_wire(),
            "8,7,9,0,10,19,11,30,12,22,13,15,1,7,2,256,4,45"
        );
    }

    #[test]
    fn act_schedule_all_off_is_one_command_back_to_normal() {
        let h = Handle::demo(HeaterState::from_status(&[0; 40]), None);
        let slots = [
            (TimeOfDay { hour: 7, minute: 0 }, false),
            (TimeOfDay { hour: 19, minute: 30 }, false),
            (TimeOfDay { hour: 22, minute: 15 }, false),
        ];
        h.act_schedule(&slots, 45);
        let actions = h.demo_actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].command().to_wire(), "0,1,1,0,2,1,4,42");
    }

    #[test]
    fn stale_report_does_not_clobber_optimistic_appointment() {
        // Device still reports 普通 while our appointment command is in
        // flight; the painted state must stay 预约.
        let reported = HeaterState::from_status(&[0; 40]);
        let action = Action::Appointment {
            mask: 0b101,
            temp: 45,
            times: vec![(0, TimeOfDay { hour: 7, minute: 0 })],
        };
        assert!(!action_agrees(&action, &reported));
        let shown = apply_optimistic(&reported, &action);
        assert!(shown.appointment_active);
        assert_eq!(shown.book_mask, 0b101);
        assert_eq!(shown.target_temp, 45);
    }

    /// op 35 only says "something changed" and carries no Status.
    #[test]
    fn part_update_without_status_yields_nothing() {
        let v = serde_json::json!({ "Id": "dev-1" });
        assert!(extract_states(&v, "dev-1").is_empty());
    }
}
