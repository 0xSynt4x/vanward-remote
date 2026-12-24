//! Protocol layer: the Vanward (万和) cloud — login, device list, HTTP
//! control writes, the WebSocket frame codec, the two register layouts and
//! the mode table. Everything here was recovered from the vendor app and
//! confirmed on the real device; see `docs/protocol.md` and `AGENTS.md`.
//!
//! Dependency-light on purpose (serde, reqwest, keyring) so the connection
//! layer and the diagnostic probe can both build on it.

pub mod client;
pub mod protocol;
pub mod store;

pub use client::{Action, Cloud, Device, HeaterState, Overview, Session};
pub use protocol::{Command, ModeInfo, MODES, Schedule, TimeOfDay};

/// Errors the UI needs to tell apart: "network is down", "server said no",
/// and "we misunderstood the server".
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("network: {0}")]
    Network(String),
    #[error("server rejected (HTTP {0}): {1}")]
    Api(u16, String),
    /// Login needs a captcha: carry the picture so the UI can show it.
    #[error("需要图形验证码")]
    Captcha { image_data_url: String, hint: String },
    #[error("protocol: {0}")]
    Protocol(String),
    #[error("storage: {0}")]
    Storage(String),
}

impl Error {
    pub fn network(m: impl Into<String>) -> Self {
        Error::Network(m.into())
    }
    pub fn api(code: u16, v: serde_json::Value) -> Self {
        // The vendor server is inconsistent about error bodies: sometimes a
        // `{Code, Message}` object, sometimes a bare JSON string
        // (`"登录失败,账号或密码错误"`), sometimes `info`. Unwrap all of them.
        let msg = match &v {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Object(_) => v
                .get("Message")
                .or_else(|| v.get("message"))
                .or_else(|| v.get("msg"))
                .or_else(|| v.get("info"))
                .or_else(|| v.get("Info"))
                .and_then(|m| m.as_str())
                .unwrap_or("rejected")
                .to_string(),
            _ => "rejected".to_string(),
        };
        Error::Api(code, msg)
    }
    pub fn protocol(m: impl Into<String>) -> Self {
        Error::Protocol(m.into())
    }
    /// Build a captcha error from a 409 body. Returns `None` if the body
    /// does not actually carry a picture.
    pub fn captcha(v: &serde_json::Value) -> Option<Self> {
        let img = v.get("img").or_else(|| v.get("Img")).and_then(|x| x.as_str())?;
        let hint = v
            .get("info")
            .or_else(|| v.get("Info"))
            .and_then(|x| x.as_str())
            .unwrap_or("请输入验证码")
            .to_string();
        Some(Error::Captcha { image_data_url: img.to_string(), hint })
    }
    pub fn storage(m: impl Into<String>) -> Self {
        Error::Storage(m.into())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_error_reads_message() {
        let v = serde_json::json!({"Code": 401, "Message": "账号或密码错误"});
        let e = Error::api(401, v);
        assert!(matches!(e, Error::Api(401, ref m) if m == "账号或密码错误"));
        assert!(e.to_string().contains("账号或密码错误"));
    }

    /// The real login failure is a bare JSON string, not an object.
    #[test]
    fn api_error_reads_bare_string() {
        let v = serde_json::json!("登录失败,账号或密码错误");
        let e = Error::api(401, v);
        assert_eq!(e.to_string(), "server rejected (HTTP 401): 登录失败,账号或密码错误");
    }

    /// A 409 with a picture becomes a Captcha error; without one it is not.
    #[test]
    fn captcha_detected_only_with_image() {
        let v = serde_json::json!({"info": "请输入验证码", "img": "data:image/jpeg;base64,AAAA"});
        assert!(matches!(Error::captcha(&v), Some(Error::Captcha { .. })));
        assert!(Error::captcha(&serde_json::json!({"info": "x"})).is_none());
    }
}
