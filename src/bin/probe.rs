//! Probe each layer the real app depends on, without needing an account:
//! HTTP+TLS to the API host, the WebSocket TLS handshake, and the Windows
//! credential store. Prints PASS/FAIL per step with the underlying error.
//!
//!   cargo run --release --bin probe

use heater_remote::core::{Cloud, Error};
use std::net::ToSocketAddrs;
use std::time::{Duration, Instant};

fn step(name: &str, f: impl FnOnce() -> Result<String, String>) {
    let t = Instant::now();
    match f() {
        Ok(detail) => println!("PASS  {name:<28} {:>6.0?}  {detail}", t.elapsed()),
        Err(e) => println!("FAIL  {name:<28} {:>6.0?}  {e}", t.elapsed()),
    }
}

fn main() {
    println!("probe start {}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs());
    println!("target: {}", std::env::consts::ARCH);

    // 1. DNS
    step("dns api host", || {
        std::net::ToSocketAddrs::to_socket_addrs("rubyuserapi.vanward.com:443")
            .map_err(|e| format!("{e}"))?
            .next()
            .map(|a| a.to_string())
            .ok_or_else(|| "no address".into())
    });
    step("dns comet host", || {
        std::net::ToSocketAddrs::to_socket_addrs("rubyusercomet.vanward.com:2301")
            .map_err(|e| format!("{e}"))?
            .next()
            .map(|a| a.to_string())
            .ok_or_else(|| "no address".into())
    });

    // 2. HTTPS to the API: an empty login is rejected by the *server*
    // (HTTP 401) if the transport works; a transport failure is a network
    // error instead.
    step("https POST /api/user/login", || {
        let cloud = Cloud::new().map_err(|e| format!("{e}"))?;
        match cloud.login("", "", "") {
            Ok(_) => Ok("unexpected success".into()),
            Err(Error::Api(code, msg)) => Ok(format!("server answered HTTP {code}: {msg}")),
            Err(e) => Err(format!("{e}")),
        }
    });

    // 3. WebSocket TLS handshake (no login frame needed for the handshake).
    step("wss handshake :2301/ws", || {
        let t = std::net::TcpStream::connect_timeout(
            &"rubyusercomet.vanward.com:2301".to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("no addr")?,
            Duration::from_secs(10),
        )
        .map_err(|e| format!("tcp: {e}"))?;
        t.set_read_timeout(Some(Duration::from_secs(10))).map_err(|e| e.to_string())?;
        t.set_write_timeout(Some(Duration::from_secs(10))).map_err(|e| e.to_string())?;
        let (ws, resp) = tungstenite::client_tls("wss://rubyusercomet.vanward.com:2301/ws", t)
            .map_err(|e| format!("{e}"))?;
        Ok(format!("status {} {:?}", resp.status(), ws.get_ref()))
    });

    // 4. Credential store: write, read back, delete.
    step("keyring round-trip", || {
        let entry = keyring::Entry::new("heater-remote-probe", "probe").map_err(|e| format!("{e}"))?;
        entry.set_password("x").map_err(|e| format!("{e}"))?;
        let back = entry.get_password().map_err(|e| format!("{e}"))?;
        let _ = entry.delete_credential();
        if back == "x" {
            Ok("ok".into())
        } else {
            Err("read back a different value".into())
        }
    });

    // 5. What the real app does at startup: is there a stored session?
    step("store::load()", || {
        match heater_remote::core::store::load() {
            Ok(Some(_)) => Ok("a session is stored".into()),
            Ok(None) => Ok("no session (fresh install)".into()),
            Err(e) => Err(format!("{e}")),
        }
    });

    // 6. End-to-end with the stored session (only with `--act`): autoLogin,
    //    read the live state over the socket, send one command, confirm it
    //    came back. `--act read` only reads; `--act temp=N` sets the target.
    let args: Vec<String> = std::env::args().collect();
    let act = args
        .iter()
        .position(|a| a == "--act")
        .and_then(|i| args.get(i + 1).cloned());
    if let Some(a) = act {
        e2e(&a);
    }
}
fn e2e(act: &str) {
    use heater_remote::runtime::{Conn, Handle};
    println!("e2e: spawning runtime with the stored session…");
    let h = Handle::spawn();
    let t0 = Instant::now();
    let mut got = None;
    // Wait up to 15 s for the first state.
    while t0.elapsed() < Duration::from_secs(15) {
        std::thread::sleep(Duration::from_millis(200));
        let _ = h.poll();
        let s = h.snapshot();
        if s.conn == Conn::Connected {
            if let Some(st) = s.state {
                got = Some(st);
                break;
            }
        }
    }
    let Some(st) = got else {
        println!("e2e: FAIL no state within 15 s (conn={:?})", h.snapshot().conn);
        return;
    };
    println!(
        "e2e: live state power={} mode={} target={} current={} mask={} slots={:?}",
        st.power, st.mode_code, st.target_temp, st.current_temp, st.book_mask, st.schedule.slots
    );
    if act == "read" {
        println!("e2e: read-only, done");
        return;
    }
    // `sched`: restore the reservation (slot 1 on at 08:54, 75℃) via the
    // single-command path the UI uses, then wait and read the final state.
    if act == "sched" {
        use heater_remote::core::TimeOfDay;
        let slots: [(TimeOfDay, bool); 3] = [
            (TimeOfDay { hour: 8, minute: 54 }, true),
            (TimeOfDay { hour: 1, minute: 26 }, false),
            (TimeOfDay { hour: 8, minute: 56 }, false),
        ];
        eprintln!("e2e: sending act_schedule (1 command)…");
        h.act_schedule(&slots, 75);
        let t1 = Instant::now();
        while t1.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(100));
            for ev in h.poll() {
                eprintln!("e2e: event {ev:?}");
            }
        }
        let s = h.snapshot().state.unwrap();
        eprintln!(
            "e2e: sched final: power={} mode={} target={} mask={} slots={:?}",
            s.power, s.mode_code, s.target_temp, s.book_mask, s.schedule.slots
        );
        std::process::exit(0);
    }
    // `off` / `on`: power toggle, confirmed by the device.
    if act == "off" || act == "on" {
        let on = act == "on";
        eprintln!("e2e: sending Power {{ on: {on} }}…");
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(9));
            eprintln!("e2e: WATCHDOG — aborting");
            std::process::exit(3);
        });
        h.act_power(on);
        wait_confirm(&h, act);
        std::process::exit(0);
    }
    // `mode=<code>,<temp>`: switch mode and wait for the device to confirm.
    if let Some(spec) = act.strip_prefix("mode=") {
        let (code, temp) = spec.split_once(',').map(|(c, t)| (c.parse::<u32>().ok(), t.parse::<u32>().ok())).unwrap_or((None, None));
        let (Some(code), Some(temp)) = (code, temp) else {
            eprintln!("e2e: bad mode spec {spec:?} (use mode=<code>,<temp>)");
            std::process::exit(2);
        };
        eprintln!("e2e: sending SwitchMode {code} @ {temp}…");
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(9));
            eprintln!("e2e: WATCHDOG — aborting");
            std::process::exit(3);
        });
        h.act_mode(code, temp);
        wait_confirm(&h, &format!("mode {code}"));
        std::process::exit(0);
    }
    let Some(temp) = act.strip_prefix("temp=").and_then(|v| v.parse::<u32>().ok()) else {
        println!("e2e: unknown action {act:?} (use `read`, `temp=N` or `mode=<code>,<temp>`)");
        return;
    };
    eprintln!("e2e: sending SetTemp {temp}…");
    h.act_temp(temp);
    wait_confirm(&h, &format!("temp {temp}"));
    std::process::exit(0);
}

/// Wait up to 6 s for the device to confirm the last action, print the
/// outcome, and print what the device reports afterwards.
fn wait_confirm(h: &heater_remote::runtime::Handle, what: &str) {
    let t1 = Instant::now();
    let mut outcome = "no confirmation within 6 s".to_string();
    let mut last_tick = Instant::now();
    while t1.elapsed() < Duration::from_secs(6) {
        std::thread::sleep(Duration::from_millis(100));
        if last_tick.elapsed() >= Duration::from_secs(1) {
            last_tick = Instant::now();
            let snap = h.snapshot();
            eprintln!("e2e: waiting… {:>4.1}s conn={:?} inflight={:?}", t1.elapsed().as_secs_f32(), snap.conn, h.inflight_debug());
        }
        for ev in h.poll() {
            eprintln!("e2e: event {ev:?}");
            if let heater_remote::runtime::Event::Done { ok, message } = ev {
                outcome = if ok { "CONFIRMED by device".into() } else { format!("FAILED: {message}") };
            }
        }
        if !outcome.starts_with("no confirmation") {
            break;
        }
    }
    let s = h.snapshot().state.unwrap();
    eprintln!(
        "e2e: {what}: {outcome}; device now reports power={} mode={} target={} current={} mask={}",
        s.power, s.mode_code, s.target_temp, s.current_temp, s.book_mask
    );
}
