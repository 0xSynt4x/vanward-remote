//! Frame codec for the vendor's WebSocket protocol.
//!
//! On the wire every payload is one binary WebSocket message holding
//! `[op: u8][len: u32 big-endian][utf-8 json]`. (That 5-byte header is the
//! vendor app's own framing, carried *inside* the WS message.)
//!
//! Kept dependency-free and blocking so the worker thread can own the socket
//! without an async runtime.

use heater_core::protocol::{FRAME_HEADER_LEN, encode_frame};
use std::io::{Error, ErrorKind};

/// Read one vendor frame from a tungstenite socket.
///
/// * `Ok(Some(frame))` — a frame was waiting.
/// * `Ok(None)` — nothing arrived before the read timeout (caller does
///   housekeeping and calls again).
/// * `Err` — the socket is gone.
pub fn read_frame<S>(sock: &mut tungstenite::WebSocket<S>) -> std::io::Result<Option<(u8, String)>>
where
    S: std::io::Read + std::io::Write,
{
    loop {
        match sock.read() {
            Ok(tungstenite::Message::Binary(bytes)) => return Ok(parse_payload(&bytes)),
            // Defensive: some builds send the same payload as a text message.
            Ok(tungstenite::Message::Text(t)) => return Ok(parse_payload(t.as_bytes())),
            Ok(tungstenite::Message::Ping(p)) => {
                let _ = write_frame_raw(sock, tungstenite::Message::Pong(p));
            }
            Ok(tungstenite::Message::Pong(_)) | Ok(tungstenite::Message::Frame(_)) => {}
            Ok(tungstenite::Message::Close(_)) => {
                return Err(Error::new(ErrorKind::ConnectionAborted, "closed by server"));
            }
            Err(tungstenite::Error::Io(e)) if would_block(&e) => return Ok(None),
            Err(e) => return Err(Error::new(ErrorKind::Other, e.to_string())),
        }
    }
}

/// Write one vendor frame as a binary WebSocket message.
pub fn write_frame<S>(sock: &mut tungstenite::WebSocket<S>, op: u8, json: &str) -> std::io::Result<()>
where
    S: std::io::Read + std::io::Write,
{
    write_frame_raw(sock, tungstenite::Message::Binary(tungstenite::Bytes::from(encode_frame(op, json))))
}

fn write_frame_raw<S>(sock: &mut tungstenite::WebSocket<S>, msg: tungstenite::Message) -> std::io::Result<()>
where
    S: std::io::Read + std::io::Write,
{
    sock.write(msg)
        .and_then(|_| sock.flush())
        .map_err(|e| Error::new(ErrorKind::Other, e.to_string()))
}

/// `[op][len:u32 BE][json]` → `(op, json)`. Short or malformed → `None`.
pub fn parse_payload(bytes: &[u8]) -> Option<(u8, String)> {
    if bytes.len() < FRAME_HEADER_LEN {
        return None;
    }
    let op = bytes[0];
    let len = u32::from_be_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]) as usize;
    // Sanity: status pushes are ~100 bytes; anything above 64 KiB is garbage.
    let end = FRAME_HEADER_LEN.saturating_add(len.min(64 * 1024)).min(bytes.len());
    Some((op, String::from_utf8_lossy(&bytes[FRAME_HEADER_LEN..end]).into_owned()))
}

fn would_block(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_login_reply() {
        let json = r#"{"Code":0,"Devices":[{"DeviceId":"d1","Status":[0,1,16]}]}"#;
        let f = encode_frame(0, json);
        assert_eq!(parse_payload(&f), Some((0, json.to_string())));
    }

    #[test]
    fn short_payload_is_none() {
        assert_eq!(parse_payload(&[0, 0, 0]), None);
    }
}
