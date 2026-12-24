//! HTTP + WebSocket client for the Vanward (万和) cloud.
//!
//! Shape of the conversation (recovered from the vendor app):
//!
//! * `POST /api/user/login` (form) → `{ User: { Uuid, Token, CometAddress }, Domain: [...] }`
//! * `POST /api/user/v1/getUserBindDevices` (form, `uuid`+`token`) → bound devices
//! * WebSocket `wss://<CometAddress>:2301/ws`, frames `[op][len:u32 BE][json]`
//!   * op 0 login  `{Id: uuid, Token: token}`
//!   * op 3 status `{Id: deviceId}`
//!   * op 4 control `{Id, Status[100], MsgId, Timestamp, Model, Series, Mode, Uuid, Token}`
//!   * op 43 push  `{Id, Status[...]}` (device state changed)
//!   * op 10 heartbeat every 60 s

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use crate::protocol::*;
use crate::{Error, Result};

const DEFAULT_HOST: &str = "https://rubyuserapi.vanward.com";
const WS_PORT: u16 = 2301;

/// How long the vendor app waits for an HTTP reply.
const HTTP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// A logged-in session. Keep this secret — it is a bearer credential.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Session {
    pub uuid: String,
    pub token: String,
    /// WebSocket host, e.g. `xxx.vanwardsmart.com`. May be empty (then use `domains`).
    #[serde(default)]
    pub comet_address: String,
    #[serde(default)]
    pub domains: Vec<String>,
}

/// Raw login response (keys are PascalCase on the wire).
#[derive(Debug, Deserialize)]
struct LoginResp {
    #[serde(default)]
    user: Option<LoginUser>,
    #[serde(default, rename = "User")]
    user_pascal: Option<LoginUser>,
    #[serde(default)]
    domain: Option<Vec<String>>,
    #[serde(default, rename = "Domain")]
    domain_pascal: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct LoginUser {
    #[serde(default, rename = "Uuid")]
    uuid: Option<String>,
    #[serde(default, rename = "Token")]
    token: Option<String>,
    #[serde(default, rename = "CometAddress")]
    comet_address: Option<String>,
}

/// One bound device as returned by `getUserBindDevices`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    /// Shown in the app header, e.g. `E60-A7Pro-33`.
    pub name: String,
    pub model: String,
    pub series: String,
    pub online: bool,
}

/// A point-in-time snapshot of the heater.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HeaterState {
    pub power: bool,
    /// Mode code as reported in P[4]. 11 = 预约中 (appointment active).
    pub mode_code: u32,
    /// Mode as a Chinese label ("普通" / "预约中"), ready for the UI.
    pub mode_label: String,
    /// Whether the appointment feature is currently running.
    pub appointment_active: bool,
    pub target_temp: u32,
    pub current_temp: u32,
    /// Appointment slot times, precomputed for the UI.
    #[serde(default)]
    pub schedule: Schedule,
    /// Which appointment slots are switched on (bit0/1/2 = slot 1/2/3).
    pub book_mask: u32,
    /// Tank freshness 0–100.
    pub freshness: u32,
    /// Remaining hot water, percent.
    pub water_remain: u32,
    /// The raw register array, padded to [`STATUS_LEN`].
    pub status: Vec<u32>,
}

impl HeaterState {
    pub fn from_status(status: &[u32]) -> Self {
        let mut padded = status.to_vec();
        padded.resize(STATUS_LEN, 0);
        let get = |i: usize| padded[i] as u32;
        Self {
            power: get(reg::POWER) == 1,
            mode_code: get(reg::MODE),
            mode_label: reported_mode(get(reg::MODE)).to_string(),
            appointment_active: get(reg::MODE) == P_MODE_APPOINTMENT_ACTIVE,
            target_temp: get(reg::TARGET_TEMP),
            current_temp: get(reg::CURRENT_TEMP),
            schedule: Schedule::from_status(&padded),
            book_mask: Schedule::mask_from_status(&padded),
            freshness: get(reg::FRESHNESS),
            water_remain: get(reg::WATER_REMAIN),
            status: padded,
        }
    }

}

/// Everything the UI needs in one call.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Overview {
    pub device: Device,
    pub state: HeaterState,
}

/// What the UI wants done. Each variant maps 1:1 onto a `Command` the
/// device has been confirmed to accept.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    /// Switch the heater on or off.
    Power { on: bool },
    /// Set the target temperature (35..=75) while on.
    SetTemp { temp: u32 },
    /// Switch to mode `code` (see [`crate::protocol::MODES`]) at `temp`.
    SwitchMode { code: u32, temp: u32 },
    /// Enter 预约 mode: which slots are on (bitmask), temperature, and any
    /// slot times to write (only for slots that are currently off).
    Appointment { mask: u32, temp: u32, #[serde(default)] times: Vec<(u8, TimeOfDay)> },
    /// Set the time of slot `k` (0-based). The slot must be off.
    SlotTime { k: u8, time: TimeOfDay },
}

impl Action {
    pub fn command(&self) -> Command {
        match *self {
            Action::Power { on } => Command::power(on),
            Action::SetTemp { temp } => Command::target_temp(temp),
            Action::SwitchMode { code, temp } => Command::switch_mode(code, temp),
            Action::Appointment { mask, temp, ref times } => {
                let mut slots = [None, None, None];
                for (k, t) in times {
                    if let Some(s) = slots.get_mut(*k as usize) {
                        *s = Some(*t);
                    }
                }
                Command::appointment(mask, temp, &slots)
            }
            Action::SlotTime { k, time } => Command::slot_time(k as usize, time),
        }
    }
}

/// HTTP client (blocking). Tiny surface: form POST → JSON.
#[derive(Debug, Clone)]
pub struct Cloud {
    host: String,
    client: reqwest::blocking::Client,
}

impl Cloud {
    pub fn new() -> Result<Self> {
        Ok(Self::with_host(DEFAULT_HOST))
    }

    pub fn with_host(host: &str) -> Self {
        let client = reqwest::blocking::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .user_agent("Mozilla/5.0 (Linux; Android 13) AppleWebKit/537.36")
            .build()
            .expect("reqwest client");
        Self {
            host: host.trim_end_matches('/').to_string(),
            client,
        }
    }

    pub fn post_form_raw(&self, path: &str, form: &[(&str, &str)]) -> Result<Value> {
        self.post_form(path, form)
    }

    fn post_form(&self, path: &str, form: &[(&str, &str)]) -> Result<Value> {
        let url = format!("{}{}", self.host, path);
        let resp = self
            .client
            .post(&url)
            .form(&form)
            .send()
            .map_err(|e| Error::network(format!("{}: {e}", path)))?;
        let status = resp.status();
        let text = resp
            .text()
            .map_err(|e| Error::network(format!("{}: cannot read body: {e}", path)))?;
        if !status.is_success() {
            // Error bodies are not reliably JSON: the login endpoint answers
            // 401 with a bare `"登录失败,账号或密码错误"`, others may be plain
            // text. Keep whatever the server said so the UI can show it.
            let v = serde_json::from_str(&text)
                .unwrap_or_else(|_| Value::String(text.trim().to_string()));
            if status.as_u16() == 409 {
                if let Some(c) = Error::captcha(&v) {
                    return Err(c);
                }
            }
            return Err(Error::api(status.as_u16(), v));
        }
        // `sendCtrlCommandToDevice` answers 200 with an empty body on success.
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        let v: Value = serde_json::from_str(&text)
            .map_err(|_| Error::protocol(format!("{}: non-JSON reply ({status})", path)))?;
        Ok(v)
    }

    /// Log in with phone number + password.
    ///
    /// The vendor app sends the password as-is over TLS; there is no
    /// client-side hashing or signing on this endpoint.
    pub fn login(&self, mobile: &str, password: &str, captcha: &str) -> Result<Session> {
        let v = self.post_form(
            "/api/user/login",
            &[
                ("mobile", mobile),
                ("password", password),
                ("code", captcha),
            ],
        )?;
        let r: LoginResp =
            serde_json::from_value(v.clone()).map_err(|_| Error::protocol("login: unexpected shape"))?;
        let user = r.user.or(r.user_pascal).ok_or_else(|| Error::protocol("login: no User"))?;
        let uuid = user.uuid.ok_or_else(|| Error::protocol("login: no Uuid"))?;
        let token = user.token.ok_or_else(|| Error::protocol("login: no Token"))?;
        Ok(Session {
            uuid,
            token,
            comet_address: user.comet_address.unwrap_or_default(),
            domains: r.domain.or(r.domain_pascal).unwrap_or_default(),
        })
    }

    pub fn devices(&self, session: &Session) -> Result<Vec<Device>> {
        let v = self.post_form(
            "/api/user/v1/getUserBindDevices",
            &[("uuid", session.uuid.as_str()), ("token", session.token.as_str())],
        )?;
        let arr = v
            .get("data")
            .or_else(|| v.get("Data"))
            .and_then(|d| d.as_array())
            .ok_or_else(|| Error::protocol("devices: no data[]"))?;
        let mut out = Vec::new();
        for d in arr {
            if let Some(dev) = device_from_json(d) {
                out.push(dev);
            }
        }
        // Devices bound to a family are NOT in the personal list. The vendor
        // app walks `userGetFamilyList` then asks each family — same here.
        let fams = self.post_form(
            "/api/user/v1/userGetFamilyList",
            &[("uuid", session.uuid.as_str()), ("token", session.token.as_str())],
        )?;
        if let Some(list) = fams.get("data").and_then(|d| d.as_array()) {
            for f in list {
                let id = f.get("id").and_then(|x| x.as_str()).unwrap_or("");
                if id.is_empty() || id == "0" {
                    continue;
                }
                let r = self.post_form(
                    "/api/user/v1/userGetFamilyDeviceDetailList",
                    &[
                        ("uuid", session.uuid.as_str()),
                        ("token", session.token.as_str()),
                        ("familyId", id),
                    ],
                )?;
                if let Some(list) = r.get("data").and_then(|d| d.as_array()) {
                    for d in list {
                        if let Some(dev) = device_from_json(d) {
                            // de-dup in case a device shows up in both lists
                            if !out.iter().any(|o| o.id == dev.id) {
                                out.push(dev);
                            }
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    /// Must be called right before opening the WebSocket.
    ///
    /// The socket server only accepts a session that has gone through this
    /// endpoint — skipping it gets `Error 1102` and a reset, even though the
    /// same token works fine on the HTTP API. The reply carries the same
    /// uuid/token (it is the call that matters, not a new credential).
    pub fn auto_login(&self, session: &Session) -> Result<Session> {
        let v = self.post_form(
            "/api/user/autoLogin",
            &[
                ("uuid", session.uuid.as_str()),
                ("token", session.token.as_str()),
                ("version", "2026082101"),
            ],
        )?;
        // Prefer whatever the server hands back; fall back to what we had.
        let find = |k: &str| -> Option<String> {
            fn go(v: &Value, k: &str) -> Option<String> {
                match v {
                    Value::Object(m) => m
                        .iter()
                        .find(|(kk, _)| kk.eq_ignore_ascii_case(k))
                        .and_then(|(_, x)| x.as_str().map(String::from))
                        .or_else(|| m.values().find_map(|x| go(x, k))),
                    _ => None,
                }
            }
            go(&v, k)
        };
        Ok(Session {
            uuid: find("uuid").unwrap_or(session.uuid.clone()),
            token: find("token").unwrap_or(session.token.clone()),
            comet_address: find("cometAddress").unwrap_or(session.comet_address.clone()),
            domains: v
                .get("Domain")
                .or_else(|| v.get("domain"))
                .and_then(|d| d.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or(session.domains.clone()),
        })
    }

    /// WebSocket URL for this session.
    pub fn ws_url(&self, session: &Session) -> String {
        let host = if !session.comet_address.is_empty() {
            session.comet_address.clone()
        } else if !session.domains.is_empty() {
            session.domains[0].clone()
        } else {
            self.host.trim_start_matches("https://").to_string()
        };
        format!("wss://{host}:{WS_PORT}/ws")
    }

    /// Send a command the way the vendor control page does: HTTP POST with a
    /// sparse `command=idx,val,…` field in Q space. The server answers 200
    /// with an empty body on success; the new state arrives on the socket.
    pub fn send_command(&self, session: &Session, device_id: &str, cmd: &Command) -> Result<()> {
        self.post_form(
            "/api/user/sendCtrlCommandToDevice",
            &[
                ("uuid", session.uuid.as_str()),
                ("token", session.token.as_str()),
                ("deviceId", device_id),
                ("command", cmd.to_wire().as_str()),
            ],
        )
        .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_from_status() {
        // Real dump from the owner's heater while the app showed
        // 加热中 / 设置温度 69 / 当前温度 69 / 普通 / 剩余热水量 100 / 储水新鲜度 优秀.
        let raw = [0,1,16,0,1,0,69,69,0,0,0,0,4,46,2,46,2,46,100,0,0,4,2,46,0,100,0,1,0,0,0,0,0,0,0,0,0,0];
        let mut s: Vec<u32> = raw.to_vec();
        s.resize(STATUS_LEN, 0);
        let st = HeaterState::from_status(&s);
        assert!(st.power);
        assert_eq!(st.mode_code, 1);
        assert_eq!(st.mode_label, "普通");
        assert!(!st.appointment_active);
        assert_eq!(st.target_temp, 69);
        assert_eq!(st.current_temp, 69);
        assert_eq!(st.water_remain, 100);
        assert_eq!(st.freshness, 100);
    }

    /// The UI sends a tagged action; it must decode into the exact wire
    /// string the device was confirmed to accept.
    #[test]
    fn action_decodes_to_command() {
        let a: Action = serde_json::from_str(
            r#"{"type":"appointment","mask":1,"temp":75,"times":[[0,{"hour":7,"minute":30}]]}"#,
        )
        .unwrap();
        assert_eq!(a.command().to_wire(), "1,1,2,256,4,75,8,7,9,30");

        let p: Action = serde_json::from_str(r#"{"type":"power","on":false}"#).unwrap();
        assert_eq!(p.command().to_wire(), "0,0,19,0");

        let s: Action = serde_json::from_str(r#"{"type":"slotTime","k":2,"time":{"hour":6,"minute":15}}"#).unwrap();
        assert_eq!(s.command().to_wire(), "12,6,13,15");

        let m: Action = serde_json::from_str(r#"{"type":"switchMode","code":32,"temp":45}"#).unwrap();
        assert_eq!(m.command().to_wire(), "0,1,1,0,2,32,4,45");
    }

    #[test]
    fn ws_url_prefers_comet_address() {
        let c = Cloud::with_host(DEFAULT_HOST);
        let s = Session {
            uuid: "u".into(),
            token: "t".into(),
            comet_address: "iot.example.com".into(),
            domains: vec!["a.example.com".into()],
        };
        assert_eq!(c.ws_url(&s), "wss://iot.example.com:2301/ws");
        let s2 = Session { comet_address: String::new(), ..s };
        assert_eq!(c.ws_url(&s2), "wss://a.example.com:2301/ws");
    }

    /// The server's real shape (PascalCase, `online` as number) must parse.
    #[test]
    fn devices_parse_pascal_case() {
        let d = serde_json::json!({
            "DeviceId": "dev-1",
            "Alias": "",
            "Online": 1,
            "Product": { "Model": "E60-A7Pro-33", "Series": "A7WW" }
        });
        let dev = device_from_json(&d).expect("parses");
        assert_eq!(dev.id, "dev-1");
        assert_eq!(dev.name, "E60-A7Pro-33"); // falls back to model
        assert_eq!(dev.series, "A7WW");
        assert!(dev.online);
    }

    #[test]
    fn devices_parse_camel_case_too() {
        let d = serde_json::json!({
            "deviceId": "dev-2",
            "alias": "浴室",
            "online": false,
            "product": { "model": "X1", "series": "Q7" }
        });
        let dev = device_from_json(&d).expect("parses");
        assert_eq!(dev.name, "浴室");
        assert!(!dev.online);
    }
}

/// Parse one device record. The server returns PascalCase keys
/// (`DeviceId`, `Product`); accept either spelling so a server-side change
/// in casing does not silently empty the list.
fn device_from_json(d: &Value) -> Option<Device> {
    let s = |obj: &Value, k: &str| -> String {
        get(obj, k).and_then(|x| x.as_str()).unwrap_or("").to_string()
    };
    let product = get(d, "product");
    let ps = |k: &str| product.map(|p| s(p, k)).unwrap_or_default();
    // `online` arrives as a bool or as a number; either way "truthy".
    let online = get(d, "online")
        .map(|x| x.as_bool().unwrap_or_else(|| x.as_i64().unwrap_or(0) != 0))
        .unwrap_or(false);
    // Prefer a user-set alias; fall back to the product model.
    let alias = s(d, "alias");
    let model = ps("model");
    let id = s(d, "deviceId");
    if id.is_empty() {
        return None;
    }
    Some(Device {
        id,
        name: if alias.is_empty() { model.clone() } else { alias },
        model,
        series: ps("series"),
        online,
    })
}

/// `"deviceId"` → `"DeviceId"`.
fn cap(k: &str) -> String {
    let mut c = k.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Look a key up preferring the capitalised spelling.
fn get<'a>(obj: &'a Value, k: &str) -> Option<&'a Value> {
    obj.get(cap(k)).or_else(|| obj.get(k))
}
