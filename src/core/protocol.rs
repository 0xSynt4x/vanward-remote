//! Vanward (万和) cloud protocol — wire-level constants and helpers.
//!
//! Everything here was recovered from the vendor app's JS bundle and the
//! product's remote control page (E60-A7Pro-33 v1.0.9), then confirmed on
//! the real device. Dependency-free so it can be unit-tested offline.
//!
//! ## Two register layouts
//!
//! The device **reports** state in one layout ("P", what op-34 pushes) but
//! **accepts commands** in a different one ("Q"). The vendor page converts
//! P→Q with a fixed permutation and only ever writes in Q space. Writing
//! P-shaped data lands values in the wrong registers — that is how an early
//! attempt to "set an appointment" switched the heater off instead.

/// WebSocket op-codes (first byte of every frame).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Op {
    Login = 0,
    Status = 3,
    Control = 4,
    Heartbeat = 10,
}

impl Op {
    pub fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Server push op = `32 | DEV_*`. Status updates arrive on `DEV_UPDATE = 2`
/// (observed as op 34 on the wire; 43 is DEV_PART_UPDATE).
pub const DEV_UPDATE: u8 = 2;
pub const PUSH_FLAG: u8 = 32;
pub const OP_STATUS_PUSH: u8 = PUSH_FLAG | DEV_UPDATE;
pub const OP_PART_UPDATE: u8 = PUSH_FLAG | 11;
pub const OP_DEV_ONLINE: u8 = PUSH_FLAG | 3;

/// Frame layout: `[op: u8][len: u32 big-endian][utf-8 json]`.
pub const FRAME_HEADER_LEN: usize = 5;

/// Build one outbound frame.
pub fn encode_frame(op: u8, json: &str) -> Vec<u8> {
    let body = json.as_bytes();
    let len = body.len() as u32;
    let mut out = Vec::with_capacity(FRAME_HEADER_LEN + body.len());
    out.push(op);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(body);
    out
}

/// Parse one inbound frame. Returns `(op, json_text)`.
pub fn decode_frame(buf: &[u8]) -> Option<(u8, String)> {
    if buf.len() < FRAME_HEADER_LEN {
        return None;
    }
    let op = buf[0];
    let len = u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize;
    let body = buf.get(FRAME_HEADER_LEN..FRAME_HEADER_LEN + len)?;
    Some((op, String::from_utf8_lossy(body).into_owned()))
}

/// Length the device pads every status push to.
pub const STATUS_LEN: usize = 40;

/// Read-side register map ("P" space) for the E60-A7Pro-33.
pub mod reg {
    /// On/off. The server's own script says `s[1] === 1 ? '已打开' : '已关闭'`.
    pub const POWER: usize = 1;
    /// Heating state: 16 = 保温中, 1..3 = 加热中, 0 = idle.
    pub const STATE: usize = 2;
    /// Appointment switch bitmask. bit0/1/2 = slot 1/2/3; bit4 (16) is set
    /// whenever the appointment feature is active (not in the page's model,
    /// firmware-side).
    pub const BOOK_FLAG: usize = 3;
    /// Mode as reported: 1 普通, 11 预约中, …
    pub const MODE: usize = 4;
    /// Heating power gear (1/2/3).
    pub const POWER_GEAR: usize = 5;
    /// Target (set) temperature.
    pub const TARGET_TEMP: usize = 6;
    /// Current (measured) temperature.
    pub const CURRENT_TEMP: usize = 7;
    /// Appointment slots as **clock times**: `[12,13] [14,15] [16,17]` =
    /// (hour, minute) for slot 1/2/3. Confirmed on the device.
    /// `0,0` = slot not set.
    pub const SLOT: [(usize, usize); 3] = [(12, 13), (14, 15), (16, 17)];
    /// Remaining hot water, percent.
    pub const WATER_REMAIN: usize = 18;
    /// Flag group (出水断电 = bit 3).
    pub const FLAG_GROUP: usize = 24;
    /// Tank freshness, 0-100.
    pub const FRESHNESS: usize = 25;
}

/// Temperature range the device accepts.
pub const TEMP_MIN: u32 = 35;
pub const TEMP_MAX: u32 = 75;

/// A clock time with minute resolution, e.g. 07:30.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TimeOfDay {
    pub hour: u8,
    pub minute: u8,
}

impl TimeOfDay {
    pub fn new(hour: u8, minute: u8) -> Option<Self> {
        if hour < 24 && minute < 60 {
            Some(Self { hour, minute })
        } else {
            None
        }
    }
}

impl std::fmt::Display for TimeOfDay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)
    }
}

/// Three appointment slots, each a clock time. `None` = not set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Schedule {
    pub slots: [Option<TimeOfDay>; 3],
}

impl Schedule {
    /// Decode the device's clock-time registers. A slot is "set" when either
    /// of its two registers is non-zero (an unset slot reads `0,0`).
    pub fn from_status(status: &[u32]) -> Self {
        let get = |i: usize| status.get(i).copied().unwrap_or(0);
        let mut slots = [None; 3];
        for (n, (h, m)) in reg::SLOT.iter().enumerate() {
            let (h, m) = (get(*h), get(*m));
            if h != 0 || m != 0 {
                slots[n] = TimeOfDay::new(h as u8, m as u8);
            }
        }
        Self { slots }
    }

    /// Switch bitmask read from P[3], masked to the three slot bits.
    pub fn mask_from_status(status: &[u32]) -> u32 {
        status.get(reg::BOOK_FLAG).copied().unwrap_or(0) & 0b111
    }
}

// ---------------------------------------------------------------------------
// Write side ("Q" space)
// ---------------------------------------------------------------------------

/// Write-side register map. Values are written as a sparse index/value list.
pub mod q {
    /// Power: 1 = on, 0 = off.
    pub const POWER: usize = 0;
    /// Appointment switch bitmask: bit0/1/2 = slot 1/2/3.
    pub const BOOK_FLAG: usize = 1;
    /// Mode: see [`MODES`].
    pub const MODE: usize = 2;
    /// Heating power gear (1/2/3).
    pub const POWER_GEAR: usize = 3;
    /// Target temperature, 35..=75.
    pub const TARGET_TEMP: usize = 4;
    /// Appointment slot k hour/minute: slot1 [8,9], slot2 [10,11], slot3 [12,13].
    pub const SLOT: [(usize, usize); 3] = [(8, 9), (10, 11), (12, 13)];
    /// "Turn off when temperature reached" flag; cleared with power off.
    pub const TURN_OFF_REACHES: usize = 19;

    /// Mode code that means "appointment is active".
    pub const MODE_APPOINTMENT: u32 = 256;

    /// Enable bit for appointment slot k (0-based).
    pub fn slot_bit(k: usize) -> u32 {
        1 << k
    }
}

/// The heating modes of the E60-A7Pro-33, exactly as the vendor page lists
/// them (`rB.modeList`). `temp` is the temperature written with the mode;
/// `adjustable` modes let the user move the slider afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModeInfo {
    /// Code in both Q (write) and P[4] (read).
    pub code: u32,
    pub name: &'static str,
    /// Temperature the page writes when entering this mode.
    pub temp: u32,
    /// `false` = the mode ships without a temperature register (智慧洗).
    pub with_temp: bool,
    /// `true` = the user may adjust the temperature in this mode.
    pub adjustable: bool,
    /// Confirmed on the real device (read back P[4] == code).
    pub verified: bool,
}

/// All modes in the order the vendor page shows them.
pub const MODES: [ModeInfo; 8] = [
    ModeInfo { code: 1,   name: "普通",     temp: 42, with_temp: true,  adjustable: true,  verified: true },
    ModeInfo { code: 12,  name: "瀑布洗",   temp: 80, with_temp: true,  adjustable: false, verified: true },
    ModeInfo { code: 3,   name: "速热洗",   temp: 42, with_temp: true,  adjustable: true,  verified: true },
    ModeInfo { code: 10,  name: "健康浴",   temp: 80, with_temp: true,  adjustable: false, verified: true },
    ModeInfo { code: 32,  name: "省电浴",   temp: 45, with_temp: true,  adjustable: false, verified: true },
    ModeInfo { code: 256, name: "预约",     temp: 75, with_temp: true,  adjustable: false, verified: true },
    // 40 did NOT take on the device (read back the previous mode); the page
    // writes it without a temperature, which may need another precondition.
    ModeInfo { code: 40,  name: "智慧洗",   temp: 42, with_temp: false, adjustable: false, verified: false },
    ModeInfo { code: 4,   name: "峰谷节能", temp: 42, with_temp: true,  adjustable: true,  verified: true },
];

pub fn mode_by_code(code: u32) -> Option<ModeInfo> {
    MODES.iter().copied().find(|m| m.code == code)
}

/// What the device reports in P[4] while the appointment feature is running.
pub const P_MODE_APPOINTMENT_ACTIVE: u32 = 11;

/// Human-readable mode for a reported P[4] value.
pub fn reported_mode(p4: u32) -> &'static str {
    match p4 {
        P_MODE_APPOINTMENT_ACTIVE => "预约中",
        c => mode_by_code(c).map(|m| m.name).unwrap_or("未知模式"),
    }
}

/// A command as a sparse `[idx, val, idx, val, …]` list in Q space — the
/// exact shape the vendor page sends to `sendCtrlCommandToDevice`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command(pub Vec<(usize, u32)>);

impl Command {
    pub fn new(pairs: impl IntoIterator<Item = (usize, u32)>) -> Self {
        Self(pairs.into_iter().collect())
    }

    /// `idx,val,idx,val` — the wire format of the `command` field.
    pub fn to_wire(&self) -> String {
        self.0
            .iter()
            .flat_map(|(i, v)| [i.to_string(), v.to_string()])
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn power(on: bool) -> Self {
        if on {
            Self::new([(q::POWER, 1)])
        } else {
            Self::new([(q::POWER, 0), (q::TURN_OFF_REACHES, 0)])
        }
    }

    pub fn target_temp(t: u32) -> Self {
        Self::new([(q::POWER, 1), (q::TARGET_TEMP, t.clamp(TEMP_MIN, TEMP_MAX))])
    }

    /// Enter appointment mode with the given slot bitmask and temperature,
    /// writing every supplied slot time in the same sparse command.
    ///
    /// Pair order matters: all slot times first, then mask / mode /
    /// temperature. That preserves the old three-step sequence's ordering
    /// (times land before the slots are enabled) without three separate
    /// HTTP commands — the heater beeps once per command, and the vendor
    /// app likewise sends one sparse command.
    pub fn appointment(mask: u32, temp: u32, slots: &[Option<TimeOfDay>; 3]) -> Self {
        let mut pairs = Vec::new();
        for (k, t) in slots.iter().enumerate() {
            if let Some(t) = t {
                let (h, m) = q::SLOT[k];
                pairs.push((h, t.hour as u32));
                pairs.push((m, t.minute as u32));
            }
        }
        pairs.extend([
            (q::BOOK_FLAG, mask & 0b111),
            (q::MODE, q::MODE_APPOINTMENT),
            (q::TARGET_TEMP, temp.clamp(TEMP_MIN, TEMP_MAX)),
        ]);
        Self::new(pairs)
    }

    /// Set slot k's time (HH:MM). Only accepted while the slot is switched off.
    pub fn slot_time(k: usize, t: TimeOfDay) -> Self {
        let (h, m) = q::SLOT[k];
        Self::new([(h, t.hour as u32), (m, t.minute as u32)])
    }

    /// Leave appointment mode back to 普通 at the given temperature.
    pub fn normal_mode(temp: u32) -> Self {
        Self::switch_mode(1, temp)
    }

    /// Switch to a mode. Mirrors the page's `sendQ2`: power on, clear the
    /// appointment mask (the page's `localAppoint` path), write the mode and
    /// its temperature. 智慧洗 (40) is written without a temperature.
    ///
    /// The temperature is **not** clamped here: fixed modes such as 瀑布洗
    /// and 健康浴 legitimately use 80 °C, above the 75 °C the slider allows.
    pub fn switch_mode(code: u32, temp: u32) -> Self {
        let base = [
            (q::POWER, 1),
            (q::BOOK_FLAG, 0),
            (q::MODE, code),
        ];
        if code == 40 {
            Self::new(base)
        } else {
            Self::new(base.into_iter().chain([(q::TARGET_TEMP, temp)]))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip() {
        let json = r#"{"Id":"abc"}"#;
        let f = encode_frame(Op::Login.as_u8(), json);
        assert_eq!(f[0], 0);
        assert_eq!(&f[1..5], &(json.len() as u32).to_be_bytes());
        assert_eq!(decode_frame(&f), Some((0, json.to_string())));
    }

    #[test]
    fn frame_too_short() {
        assert_eq!(decode_frame(&[4, 0, 0]), None);
    }

    /// The real register dump after the owner set slot 1 to 10:30 and we
    /// wrote slot 2 = 14:00 (while the appointment feature was on).
    #[test]
    fn schedule_decodes_clock_times() {
        let mut s = vec![0u32; STATUS_LEN];
        s[12] = 10; s[13] = 30;
        s[14] = 14; s[15] = 0;
        s[16] = 8; s[17] = 0;
        let sch = Schedule::from_status(&s);
        assert_eq!(sch.slots[0].map(|t| t.to_string()), Some("10:30".into()));
        assert_eq!(sch.slots[1].map(|t| t.to_string()), Some("14:00".into()));
        assert_eq!(sch.slots[2].map(|t| t.to_string()), Some("08:00".into()));
    }

    #[test]
    fn unset_slot_is_none() {
        let mut s = vec![0u32; STATUS_LEN];
        s[12] = 10; s[13] = 30;
        let sch = Schedule::from_status(&s);
        assert_eq!(sch.slots[1], None);
        assert_eq!(sch.slots[2], None);
    }

    /// Slot switches live in the low three bits of P[3]; bit4 is the
    /// "appointment feature active" flag and must be masked off.
    #[test]
    fn book_mask_masks_off_feature_bit() {
        let mut s = vec![0u32; STATUS_LEN];
        s[3] = 17; // slot 1 on + feature bit
        assert_eq!(Schedule::mask_from_status(&s), 1);
        s[3] = 23; // all three on + feature bit
        assert_eq!(Schedule::mask_from_status(&s), 7);
    }

    /// Wire strings must match the vendor page byte for byte.
    #[test]
    fn command_wire_format() {
        assert_eq!(Command::power(true).to_wire(), "0,1");
        assert_eq!(Command::power(false).to_wire(), "0,0,19,0");
        assert_eq!(Command::target_temp(75).to_wire(), "0,1,4,75");
        assert_eq!(Command::target_temp(99).to_wire(), "0,1,4,75"); // clamped
        let c = Command::appointment(1, 75, &[Some(TimeOfDay::new(7, 30).unwrap()), None, None]);
        assert_eq!(c.to_wire(), "8,7,9,30,1,1,2,256,4,75");
        let all = Command::appointment(
            0b111,
            45,
            &[
                Some(TimeOfDay::new(7, 0).unwrap()),
                Some(TimeOfDay::new(19, 30).unwrap()),
                Some(TimeOfDay::new(22, 15).unwrap()),
            ],
        );
        assert_eq!(
            all.to_wire(),
            "8,7,9,0,10,19,11,30,12,22,13,15,1,7,2,256,4,45",
            "one command: all times first, then mask/mode/temp"
        );
        assert_eq!(Command::slot_time(1, TimeOfDay::new(14, 0).unwrap()).to_wire(), "10,14,11,0");
        assert_eq!(Command::normal_mode(42).to_wire(), "0,1,1,0,2,1,4,42");
        assert_eq!(Command::switch_mode(12, 80).to_wire(), "0,1,1,0,2,12,4,80");
        assert_eq!(Command::switch_mode(40, 42).to_wire(), "0,1,1,0,2,40");
        assert_eq!(mode_by_code(32).unwrap().name, "省电浴");
    }
}
