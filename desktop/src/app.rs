//! Application state, animation and interaction. No UI library here: the
//! app owns plain values, `tick` eases them toward targets every frame,
//! and `draw::*` reads them. Input arrives as pointer/key events from the
//! winit loop and is answered with "did anything change".

use crate::geo::{Pos, Rect};
use crate::hit::{self, Hit};
use crate::theme::{self, ModeId};
use heater_core::{HeaterState, TimeOfDay};
use heater_runtime::{Conn, Event, Handle};
use tiny_skia::Color;

pub const PANEL_W: f32 = theme::PANEL_W;
pub const PANEL_H: f32 = theme::PANEL_H;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heat {
    Heating,
    Keep,
    Standby,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub time: TimeOfDay,
    pub temp: u32,
    pub on: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sheet {
    Reserve,
    Time { slot: usize, pick: TimeOfDay },
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelColumn {
    Hour,
    Minute,
}

/// One time-picker column being dragged. Only `column` moves; the other
/// column keeps its value (dragging both was the reported bug).
#[derive(Debug, Clone, Copy)]
pub struct WheelDrag {
    pub column: WheelColumn,
    /// Pointer y at press.
    pub y0: f32,
    /// Column value at press.
    pub value0: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Login,
    Main,
}

struct Toast {
    text: String,
    age: f32,
}

/// Build the runtime handle the process should use. `HEATER_DEMO=<state>`
/// paints a fixed state and never touches the cloud.
pub fn runtime_for_env() -> (Handle, Option<&'static str>) {
    match std::env::var("HEATER_DEMO").ok().as_deref() {
        None => (Handle::spawn(), None),
        Some(d) => {
            let s = demo_state(d);
            let info = heater_runtime::DeviceInfo {
                name: "E60-A7Pro-33".into(),
                model: "E60-A7Pro-33".into(),
                online: true,
            };
            let h = Handle::demo(s, Some(info));
            (h, Some(Box::leak(d.to_string().into_boxed_str())))
        }
    }
}

fn demo_state(d: &str) -> HeaterState {
    use heater_core::protocol::reg;
    let mut s = vec![0u32; heater_core::protocol::STATUS_LEN];
    s[reg::POWER] = 1;
    s[reg::TARGET_TEMP] = 50;
    s[reg::CURRENT_TEMP] = 46;
    s[reg::WATER_REMAIN] = 68;
    s[reg::FRESHNESS] = 92;
    s[reg::MODE] = 1;
    s[reg::STATE] = 1;
    match d {
        "keep" => {
            s[reg::STATE] = 16;
            s[reg::CURRENT_TEMP] = 50;
        }
        "standby" => s[reg::STATE] = 0,
        "off" => {
            s[reg::POWER] = 0;
            s[reg::STATE] = 0;
        }
        "reserve" | "time" | "reserve-sheet" => {
            s[reg::MODE] = heater_core::protocol::P_MODE_APPOINTMENT_ACTIVE;
            s[reg::BOOK_FLAG] = 1 | 16;
            s[reg::TARGET_TEMP] = 45;
            s[12] = 7;
            s[13] = 0;
            s[14] = 19;
            s[15] = 30;
            s[16] = 22;
            s[17] = 0;
        }
        "login" => {
            s[reg::POWER] = 0;
        }
        "offline" | "toast" => {}
        _ => {}
    }
    HeaterState::from_status(&s)
}

pub struct App {
    pub rt: Handle,
    pub view: View,
    pub sheet: Option<Sheet>,
    pub sheet_t: f32,
    sheet_prev: Option<Sheet>,
    pub draft: Option<[Slot; 3]>,
    /// Reservation slots as saved on this machine — the source of truth.
    /// Device registers are only readable in appointment mode; outside it
    /// the firmware recycles them as a clock (the vendor app's bug).
    pub saved_slots: [Slot; 3],
    pub sw_anim: [f32; 3],
    pub wheel_h: f32,
    pub wheel_m: f32,
    pub wheel_drag: Option<WheelDrag>,
    pub adjusting_until: f32,
    /// Local temperature preview while dragging the ring / scrolling.
    /// Shown instead of the device-reported target so a status push
    /// mid-drag cannot yank the arc back; only sent to the heater once,
    /// on release (drag) or after scrolling stops (wheel).
    preview_target: Option<u32>,
    /// Target when the preview began (or last value actually sent).
    /// Releasing back at this value sends nothing.
    preview_base: Option<u32>,
    /// Wheel debounce deadline (app time) for sending the preview.
    preview_deadline: Option<f32>,
    /// Preview already sent; kept on screen until the device report
    /// agrees (optimistic display) or the confirm window lapses.
    preview_committed: bool,
    preview_commit_t: f32,
    pub phone: String,
    pub password: String,
    pub login_err: String,
    pub logging_in: bool,
    pub account: String,
    pub device_name: String,
    pub close_requested: bool,
    pub minimize_requested: bool,
    /// Set by anything that changes what the panel should look like.
    pub needs_redraw: bool,
    /// True after a frame while an ease is still running.
    pub animating: bool,
    toast: Option<Toast>,
    drag_deg: Option<f32>,
    pub hover: Option<Hit>,
    pub pressed: Option<Hit>,
    pub cursor: Option<Pos>,
    pub focus: Option<Hit>,
    t: f32,

    // ---- Animated values ----
    pub a_arc_frac: f32,
    pub a_arc_lo: Color,
    pub a_arc_hi: Color,
    pub a_glow_bottom: Color,
    pub a_big: Color,
    pub a_big_num: f32,
    pub a_show_target: f32,
    pub a_halo: f32,
    pub a_dim: f32,
    pub a_off: f32,
    pub a_mode_sel: [f32; 7],
    pub a_conn: Color,
    pub a_thumb_hot: f32,
    pub a_toast: f32,
    pub a_mode_press: [f32; 7],
    pub a_mode_hover: [f32; 7],
    /// Mode tooltip: which cell it belongs to (kept while fading out)
    /// and its fade/rise progress.
    pub tooltip_mode: Option<usize>,
    pub a_tooltip: f32,
    pub a_power_press: f32,
}

impl App {
    pub fn new(rt: Handle) -> Self {
        Self {
            rt,
            view: View::Login,
            sheet: None,
            sheet_t: 0.0,
            sheet_prev: None,
            draft: None,
            saved_slots: crate::persist::load_slots(),
            sw_anim: [0.0; 3],
            wheel_h: 7.0,
            wheel_m: 0.0,
            wheel_drag: None,
            adjusting_until: 0.0,
            preview_target: None,
            preview_base: None,
            preview_deadline: None,
            preview_committed: false,
            preview_commit_t: 0.0,
            phone: String::new(),
            password: String::new(),
            login_err: String::new(),
            logging_in: false,
            account: String::new(),
            device_name: String::new(),
            close_requested: false,
            minimize_requested: false,
            needs_redraw: true,
            animating: false,
            toast: None,
            drag_deg: None,
            hover: None,
            pressed: None,
            cursor: None,
            focus: None,
            t: 0.0,
            a_arc_frac: 0.0,
            a_arc_lo: theme::warm_lo(),
            a_arc_hi: theme::warm_hi(),
            a_glow_bottom: Color::TRANSPARENT,
            a_big: theme::text_main(),
            a_big_num: 0.0,
            a_show_target: 0.0,
            a_halo: 0.0,
            a_dim: 0.0,
            a_off: 0.0,
            a_mode_sel: [0.0; 7],
            a_conn: Color::TRANSPARENT,
            a_thumb_hot: 0.0,
            a_toast: 0.0,
            a_mode_press: [0.0; 7],
            a_mode_hover: [0.0; 7],
            tooltip_mode: None,
            a_tooltip: 0.0,
            a_power_press: 0.0,
        }
    }

    /// Demo/screenshot setup: open the right view/sheet for `HEATER_DEMO`.
    pub fn apply_demo(&mut self, demo: &str) {
        self.device_name = "E60-A7Pro-33".into();
        self.account = "138****8888".into();
        match demo {
            "login" => {
                self.rt.demo_clear();
                self.rt.demo_set_conn(Conn::Disconnected);
                self.view = View::Login;
                self.focus = Some(Hit::Phone);
            }
            "offline" => {
                self.view = View::Main;
                self.rt.demo_set_conn(Conn::Disconnected);
            }
            "reserve-sheet" | "time" => {
                self.view = View::Main;
                self.draft = Some(self.saved_slots);
                self.sw_anim = self.saved_slots.map(|s| if s.on { 1.0 } else { 0.0 });
                if demo == "time" {
                    self.wheel_h = 19.0;
                    self.wheel_m = 30.0;
                    self.sheet = Some(Sheet::Time {
                        slot: 1,
                        pick: TimeOfDay {
                            hour: 19,
                            minute: 30,
                        },
                    });
                } else {
                    self.sheet = Some(Sheet::Reserve);
                }
                self.sheet_t = 1.0;
                self.sheet_prev = self.sheet.clone();
                self.a_dim = 1.0;
            }
            "settings" => {
                self.view = View::Main;
                self.sheet = Some(Sheet::Settings);
                self.sheet_t = 1.0;
                self.sheet_prev = self.sheet.clone();
                self.a_dim = 1.0;
            }
            "dragging" => {
                // Mid-drag preview: device still reports 50, ring shows 62.
                self.view = View::Main;
                self.preview_target = Some(62);
                self.preview_base = Some(50);
                self.adjusting_until = 999.0;
                self.a_thumb_hot = 1.0;
            }
            "hover" | "hover-edge" => {
                self.view = View::Main;
                let i = if demo == "hover" { 1 } else { 6 };
                self.hover = Some(Hit::Mode(i));
                self.a_mode_hover[i] = 1.0;
                self.tooltip_mode = Some(i);
                self.a_tooltip = 1.0;
            }
            "toast" => {
                self.view = View::Main;
                self.toast("速热洗 · 42℃");
            }
            _ => {
                self.view = View::Main;
            }
        }
        self.needs_redraw = true;
    }

    pub fn needs_redraw(&self) -> bool {
        self.needs_redraw || self.animating
    }

    /// Whether to log per-stage draw timings (set by `RUST_LOG=debug`).
    pub fn log_enabled(&self) -> bool {
        log::log_enabled!(log::Level::Debug)
    }

    // ---- Derived state -------------------------------------------------------

    pub fn state(&self) -> Option<HeaterState> {
        self.rt.snapshot().state
    }

    pub fn conn(&self) -> Conn {
        self.rt.snapshot().conn
    }

    pub fn current_mode(&self) -> Option<ModeId> {
        let s = self.state()?;
        if s.appointment_active || s.mode_code == heater_core::protocol::P_MODE_APPOINTMENT_ACTIVE {
            return Some(ModeId::Reserve);
        }
        ModeId::from_code(s.mode_code)
    }

    pub fn adjustable(&self) -> bool {
        match (self.state(), self.current_mode()) {
            (Some(s), Some(m)) => s.power && m.adjustable(),
            _ => false,
        }
    }

    pub fn target_temp(&self) -> u32 {
        self.preview_target
            .unwrap_or_else(|| self.state().map(|s| s.target_temp).unwrap_or(42))
    }

    pub fn current_temp(&self) -> u32 {
        self.state().map(|s| s.current_temp).unwrap_or(0)
    }

    pub fn heat(&self) -> Heat {
        match self.state() {
            Some(s) if !s.power => Heat::Off,
            Some(s) => match s
                .status
                .get(heater_core::protocol::reg::STATE)
                .copied()
                .unwrap_or(0)
            {
                16 => Heat::Keep,
                1..=3 => Heat::Heating,
                _ => Heat::Standby,
            },
            None => Heat::Off,
        }
    }

    fn adjusting(&self) -> bool {
        self.t < self.adjusting_until
    }

    /// Slots as the device reports them. Only meaningful while appointment
    /// mode is active — outside it the registers hold the clock.
    pub fn reported_slots(&self) -> Option<[Slot; 3]> {
        let s = self.state()?;
        if !s.appointment_active {
            return None;
        }
        Some(std::array::from_fn(|k| Slot {
            time: s.schedule.slots[k].unwrap_or(self.saved_slots[k].time),
            temp: self.saved_slots[k].temp,
            on: s.book_mask & (1 << k) != 0,
        }))
    }

    pub fn next_slot(&self) -> Option<(TimeOfDay, u32)> {
        let slots = self.draft.unwrap_or(self.saved_slots);
        slots
            .iter()
            .filter(|s| s.on)
            .map(|s| (s.time, s.temp))
            .min_by_key(|(t, _)| (t.hour, t.minute))
    }

    /// Ring box in panel points.
    pub fn ring_rect(&self) -> Rect {
        Rect::new(
            (PANEL_W - theme::RING_BOX) / 2.0,
            theme::TOPBAR_H + 2.0,
            theme::RING_BOX,
            theme::RING_BOX,
        )
    }

    // ---- Actions ------------------------------------------------------------

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            age: 0.0,
        });
        self.needs_redraw = true;
    }

    /// Update the local preview only — never sends. Dragging used to call
    /// `act_temp` on every pointer move (20° of drag = 20 commands, the
    /// heater beeping at each); now the command goes out once, from
    /// `commit_preview`, on release / after the wheel stops.
    pub fn set_target(&mut self, temp: u32) {
        self.preview_temp(temp, None);
    }

    fn preview_temp(&mut self, temp: u32, send_at: Option<f32>) {
        if !self.adjustable() {
            return;
        }
        if self.preview_target.is_none() {
            self.preview_base = Some(self.state().map(|s| s.target_temp).unwrap_or(42));
        } else if self.preview_committed {
            // A fresh adjustment after the last send: compare against the
            // value the heater was last told, not the stale report.
            self.preview_base = self.preview_target;
            self.preview_committed = false;
        }
        self.preview_target = Some(temp.clamp(35, 75));
        self.preview_deadline = send_at;
        self.adjusting_until = self.t + 1.5;
        self.needs_redraw = true;
    }

    /// Send the previewed temperature, once. No-op if it is back where it
    /// started. The preview stays on screen until the device report
    /// agrees, so the arc does not flicker back while HTTP is in flight.
    fn commit_preview(&mut self) {
        let Some(temp) = self.preview_target else {
            return;
        };
        if self.preview_committed {
            return;
        }
        self.preview_deadline = None;
        self.adjusting_until = self.t + 1.5;
        if Some(temp) == self.preview_base {
            self.clear_preview();
            return;
        }
        self.rt.act_temp(temp);
        self.preview_committed = true;
        self.preview_commit_t = self.t;
        self.needs_redraw = true;
    }

    fn clear_preview(&mut self) {
        self.preview_target = None;
        self.preview_base = None;
        self.preview_deadline = None;
        self.preview_committed = false;
        self.needs_redraw = true;
    }

    pub fn switch_mode(&mut self, m: ModeId) {
        self.clear_preview();
        if m == ModeId::Reserve {
            self.open_reserve();
            return;
        }
        let was_on = self.state().map(|s| s.power).unwrap_or(false);
        self.rt.act_mode(m.code(), m.temp());
        self.toast(if was_on {
            format!("{} · {}℃", m.label(), m.temp())
        } else {
            format!("已开机 · {} · {}℃", m.label(), m.temp())
        });
    }

    pub fn toggle_power(&mut self) {
        self.clear_preview();
        let on = !self.state().map(|s| s.power).unwrap_or(false);
        self.rt.act_power(on);
        self.toast(if on { "已开机" } else { "已关机" });
    }

    pub fn open_reserve(&mut self) {
        if self.state().map(|s| s.power).unwrap_or(false) {
            // If appointment mode is already running, its registers are
            // readable: adopt any change made from the phone app into the
            // local copy. Otherwise show the local copy untouched — never
            // the clock garbage the registers hold in other modes.
            if let Some(reported) = self.reported_slots() {
                if reported != self.saved_slots {
                    self.saved_slots = reported;
                    crate::persist::save_slots(&self.saved_slots);
                }
            }
            self.draft = Some(self.saved_slots);
            self.sw_anim = self.saved_slots.map(|s| if s.on { 1.0 } else { 0.0 });
            self.sheet = Some(Sheet::Reserve);
            self.needs_redraw = true;
        }
    }

    pub fn open_time_picker(&mut self, k: usize) {
        let Some(d) = self.draft.as_ref() else { return };
        if d[k].on {
            self.toast("先关闭该预约才能改时间");
            return;
        }
        self.wheel_h = d[k].time.hour as f32;
        self.wheel_m = d[k].time.minute as f32;
        self.sheet = Some(Sheet::Time {
            slot: k,
            pick: d[k].time,
        });
        self.needs_redraw = true;
    }

    pub fn confirm_reserve(&mut self) {
        let Some(draft) = self.draft.take() else {
            return;
        };
        self.sheet = None;
        self.clear_preview();
        // Save locally first, then re-send the whole setup: entering
        // appointment mode always rewrites every slot time from the local
        // copy, so switching modes can never scramble them.
        self.saved_slots = draft;
        crate::persist::save_slots(&self.saved_slots);
        let slots: [(TimeOfDay, u32, bool); 3] =
            std::array::from_fn(|k| (draft[k].time, draft[k].temp, draft[k].on));
        self.rt.act_schedule(&slots);
        let on: Vec<String> = draft
            .iter()
            .filter(|s| s.on)
            .map(|s| s.time.to_string())
            .collect();
        self.toast(if on.is_empty() {
            "预约已全部关闭".into()
        } else {
            format!("预约模式 · {}", on.join(" / "))
        });
    }

    pub fn cancel_sheet(&mut self) {
        match self.sheet.take() {
            Some(Sheet::Time { .. }) => self.sheet = Some(Sheet::Reserve),
            _ => self.draft = None,
        }
        self.needs_redraw = true;
    }

    pub fn submit_login(&mut self) {
        let phone = self.phone.trim().to_string();
        if phone.len() != 11
            || !phone.chars().all(|c| c.is_ascii_digit())
            || !phone.starts_with('1')
        {
            self.login_err = "手机号格式不正确".into();
            self.needs_redraw = true;
            return;
        }
        if self.password.is_empty() {
            self.login_err = "请输入密码".into();
            self.needs_redraw = true;
            return;
        }
        self.login_err.clear();
        self.logging_in = true;
        self.rt.login(&phone, &self.password);
        self.needs_redraw = true;
    }

    pub fn logout(&mut self) {
        self.clear_preview();
        self.sheet = None;
        self.rt.logout();
        self.view = View::Login;
        self.phone.clear();
        self.password.clear();
        self.login_err.clear();
        self.account.clear();
        self.needs_redraw = true;
    }

    // ---- Input --------------------------------------------------------------

    pub fn pointer_moved(&mut self, p: Pos) -> bool {
        self.cursor = Some(p);
        let mut changed = false;
        if self.pressed == Some(Hit::Ring) {
            let c = self.ring_rect().center();
            self.ring_drag_to((p.x - c.x, p.y - c.y));
            changed = true;
        }
        if let Some(Sheet::Time { .. }) = self.sheet {
            if let Some(drag) = self.wheel_drag {
                let dy = p.y - drag.y0;
                match drag.column {
                    WheelColumn::Hour => {
                        self.wheel_h = (drag.value0 - dy / 38.0).clamp(0.0, 23.0);
                    }
                    WheelColumn::Minute => {
                        self.wheel_m = (drag.value0 - dy / 38.0).clamp(0.0, 59.0);
                    }
                }
                changed = true;
            }
        }
        let h = hit::test(self, p);
        if h != self.hover {
            self.hover = h;
            changed = true;
        }
        changed
    }

    pub fn pointer_left(&mut self) {
        self.hover = None;
        self.cursor = None;
    }

    /// Button pressed at `p`. Returns true if a widget took it (so the
    /// window should not start dragging).
    pub fn pointer_down(&mut self, p: Pos) -> bool {
        self.cursor = Some(p);
        if !matches!(hit::test(self, p), Some(Hit::Phone) | Some(Hit::Password)) {
            self.focus = None;
        }
        match hit::test(self, p) {
            None => false,
            Some(h) => {
                self.pressed = Some(h);
                match h {
                    Hit::Ring => {
                        self.drag_deg = None;
                        self.a_thumb_hot = 1.0;
                        let c = self.ring_rect().center();
                        self.ring_drag_to((p.x - c.x, p.y - c.y));
                    }
                    Hit::Mode(i) => self.a_mode_press[i] = 1.0,
                    Hit::Power => self.a_power_press = 1.0,
                    Hit::WheelHour => {
                        self.wheel_drag = Some(WheelDrag {
                            column: WheelColumn::Hour,
                            y0: p.y,
                            value0: self.wheel_h,
                        });
                    }
                    Hit::WheelMin => {
                        self.wheel_drag = Some(WheelDrag {
                            column: WheelColumn::Minute,
                            y0: p.y,
                            value0: self.wheel_m,
                        });
                    }
                    _ => {}
                }
                self.needs_redraw = true;
                true
            }
        }
    }

    pub fn pointer_up(&mut self, p: Pos) {
        let was = self.pressed.take();
        if was == Some(Hit::Ring) {
            // Drag over: one command with the final temperature.
            self.drag_deg = None;
            self.commit_preview();
        }
        self.wheel_drag = None;
        let now = hit::test(self, p);
        // A click only fires if press and release land on the same widget.
        if was.is_some() && was == now {
            if let Some(h) = now {
                self.activate(h);
            }
        }
        for i in 0..7 {
            if self.a_mode_press[i] > 0.0 {
                self.a_mode_press[i] = 0.0;
                self.needs_redraw = true;
            }
        }
        if self.a_power_press > 0.0 {
            self.a_power_press = 0.0;
            self.needs_redraw = true;
        }
        self.needs_redraw = true;
    }

    fn activate(&mut self, h: Hit) {
        match h {
            Hit::Close => self.close_requested = true,
            Hit::Minimize => self.minimize_requested = true,
            Hit::Gear => self.sheet = Some(Sheet::Settings),
            Hit::Power => self.toggle_power(),
            Hit::Mode(i) => {
                if let Some(m) = ModeId::ALL.get(i).copied() {
                    if self.state().map(|s| s.power).unwrap_or(false) || m != ModeId::Reserve {
                        self.switch_mode(m);
                    }
                }
            }
            Hit::ReserveConfirm => self.confirm_reserve(),
            Hit::SlotTime(k) => {
                if let Some(d) = self.draft.as_ref() {
                    if d[k].on {
                        self.toast("先关闭该预约才能改时间");
                    } else {
                        self.open_time_picker(k);
                    }
                }
            }
            Hit::SlotDec(k) | Hit::SlotInc(k) => {
                if let Some(d) = self.draft.as_mut() {
                    if !d[k].on {
                        let one = if matches!(h, Hit::SlotInc(_)) {
                            1u32
                        } else {
                            u32::MAX
                        };
                        d[k].temp = d[k].temp.wrapping_add(one).clamp(35, 75);
                    }
                }
            }
            Hit::SlotSwitch(k) => {
                if let Some(d) = self.draft.as_mut() {
                    d[k].on = !d[k].on;
                    self.sw_anim[k] = if d[k].on { 0.0 } else { 1.0 };
                }
            }
            Hit::TimeOk => {
                if let Some(Sheet::Time { slot, .. }) = self.sheet {
                    let t = TimeOfDay {
                        hour: self.wheel_h.round() as u8,
                        minute: self.wheel_m.round() as u8,
                    };
                    if let Some(d) = self.draft.as_mut() {
                        d[slot].time = t;
                    }
                    self.sheet = Some(Sheet::Reserve);
                }
            }
            Hit::TimeCancel => self.cancel_sheet(),
            Hit::SheetOutside => self.cancel_sheet(),
            Hit::Logout => self.logout(),
            Hit::LoginSubmit => self.submit_login(),
            Hit::Phone | Hit::Password => self.focus = Some(h),
            _ => {}
        }
        self.needs_redraw = true;
    }

    pub fn wheel(&mut self, dy: f32) -> bool {
        if let Some(Sheet::Time { .. }) = self.sheet {
            if let Some(p) = self.cursor {
                if hit::test(self, p).map_or(false, |h| matches!(h, Hit::WheelHour | Hit::WheelMin))
                {
                    let is_hour = hit::test(self, p) == Some(Hit::WheelHour);
                    let rows = dy / 38.0;
                    if is_hour {
                        self.wheel_h = (self.wheel_h + rows).clamp(0.0, 23.0);
                    } else {
                        self.wheel_m = (self.wheel_m + rows).clamp(0.0, 59.0);
                    }
                    self.needs_redraw = true;
                    return true;
                }
            }
            return false;
        }
        if self
            .cursor
            .map_or(false, |p| hit::test(self, p) == Some(Hit::Ring))
            && self.adjustable()
        {
            let step = if dy > 0.0 { -1i32 } else { 1 };
            let t = self.target_temp() as i32 + step;
            // Preview only; tick sends once scrolling has stopped ~600 ms.
            self.preview_temp(t.clamp(35, 75) as u32, Some(self.t + 0.6));
            self.a_thumb_hot = 1.0;
            return true;
        }
        false
    }

    pub fn key(&mut self, ev: winit::event::KeyEvent) -> bool {
        use winit::keyboard::{Key, NamedKey};
        if !ev.state.is_pressed() {
            return false;
        }
        let mut changed = false;
        if self.view == View::Login {
            if ev.logical_key == Key::Named(NamedKey::Tab) {
                self.focus = Some(if self.focus == Some(Hit::Password) {
                    Hit::Phone
                } else {
                    Hit::Password
                });
                return true;
            }
            match &ev.logical_key {
                Key::Named(NamedKey::Enter) => self.submit_login(),
                Key::Character(c) if c.chars().all(|ch| !ch.is_control()) => {
                    self.focus = Some(self.focus.unwrap_or(Hit::Phone));
                    let digits_only = self.focus != Some(Hit::Password);
                    let field = if self.focus == Some(Hit::Password) {
                        &mut self.password
                    } else {
                        &mut self.phone
                    };
                    for ch in c.chars() {
                        if digits_only && !ch.is_ascii_digit() {
                            continue;
                        }
                        field.push(ch);
                    }
                    changed = true;
                }
                Key::Named(NamedKey::Backspace) => {
                    let field = if self.focus == Some(Hit::Password) {
                        &mut self.password
                    } else {
                        &mut self.phone
                    };
                    field.pop();
                    changed = true;
                }
                _ => {}
            }
        } else if ev.logical_key == Key::Named(NamedKey::Escape) && self.sheet.is_some() {
            self.cancel_sheet();
            changed = true;
        }
        if changed {
            self.needs_redraw = true;
        }
        changed
    }

    /// Ring drag: pointer at `v` relative to the ring centre.
    ///
    /// Design rule: 35℃ at 12 o'clock, clockwise a full turn to 75℃. Past
    /// 12 o'clock clockwise sticks at 75; anti-clockwise sticks at 35; coming
    /// back follows the pointer.
    fn ring_drag_to(&mut self, v: (f32, f32)) {
        if v.0.hypot(v.1) < 20.0 {
            return;
        }
        let deg = (v.0.atan2(-v.1).to_degrees() + 360.0) % 360.0;
        let mut deg = deg;
        match self.drag_deg {
            None => {
                let cur = self.target_temp();
                if deg < 45.0 && cur > 65 {
                    deg += 360.0;
                } else if deg > 315.0 && cur < 45 {
                    deg = 0.0;
                }
            }
            Some(last) => {
                if last > 270.0 && deg < 90.0 {
                    deg += 360.0;
                } else if last < 90.0 && deg > 270.0 {
                    deg = 0.0;
                } else if last >= 360.0 && deg > 270.0 {
                    deg += 360.0;
                }
            }
        }
        self.drag_deg = Some(deg);
        let t = 35.0 + (deg / 360.0) * 40.0;
        self.set_target(t.round().clamp(35.0, 75.0) as u32);
    }

    // ---- Frame --------------------------------------------------------------

    fn on_event(&mut self, ev: Event) {
        match ev {
            Event::Done { ok: false, message } => {
                if self.preview_committed {
                    self.clear_preview();
                }
                self.toast(message)
            }
            Event::Done { ok: true, .. } => {}
            Event::State(_) | Event::Conn(_) => {}
            Event::LoggedIn(r) => {
                self.logging_in = false;
                match r {
                    Ok(info) => {
                        self.view = View::Main;
                        self.device_name = info.name;
                        self.account = mask_phone(&self.phone);
                        self.login_err.clear();
                        self.password.clear();
                        self.toast("登录成功");
                    }
                    Err(e) => self.login_err = e,
                }
            }
        }
    }

    /// Advance animations. Returns true while anything is still easing.
    pub fn tick(&mut self, dt: f32) -> bool {
        self.t += dt;
        for ev in self.rt.poll() {
            self.on_event(ev);
        }
        if let Some(at) = self.preview_deadline {
            if self.t >= at {
                self.commit_preview();
            }
        }
        if self.preview_committed {
            let agreed = self
                .state()
                .map(|s| Some(s.target_temp) == self.preview_target)
                .unwrap_or(false);
            // Confirm window in runtime is 4 s; give it a little slack,
            // then fall back to whatever the device reports.
            if agreed || self.t - self.preview_commit_t > 4.5 {
                self.clear_preview();
            }
        }
        if self.view == View::Login
            && self.conn() != Conn::Disconnected
            && self.state().is_some()
            && self.logging_in == false
            && self.phone.is_empty()
        {
            self.view = View::Main;
            if let Some(d) = self.rt.snapshot().device {
                self.device_name = d.name;
            }
        }
        if let Some(t) = self.toast.as_mut() {
            t.age += dt;
            if t.age > 1.9 {
                self.toast = None;
            }
        }

        let heat = self.heat();
        let (arc_lo, arc_hi, glow_b, glow_a) = match heat {
            Heat::Heating => (
                theme::warm_lo(),
                theme::warm_hi(),
                Color::from_rgba8(232, 150, 90, 255),
                0.20,
            ),
            Heat::Keep => (
                theme::keep_lo(),
                theme::keep_hi(),
                Color::from_rgba8(110, 200, 180, 255),
                0.16,
            ),
            Heat::Standby => (
                theme::cool_lo(),
                theme::cool_hi(),
                Color::from_rgba8(111, 195, 223, 255),
                0.14,
            ),
            Heat::Off => (
                theme::cool_lo(),
                theme::cool_hi(),
                Color::from_rgba8(120, 135, 155, 255),
                0.05,
            ),
        };
        let power = heat != Heat::Off;
        let adjusting = self.adjusting();
        let target = self.target_temp();
        let current = self.current_temp();

        // `ease`/`ease_c` are free functions so they can all write `busy`.
        fn ease(cur: &mut f32, to: f32, dt: f32) -> bool {
            *cur = theme::approach(*cur, to, dt);
            if theme::settled(*cur, to) {
                *cur = to;
                false
            } else {
                true
            }
        }
        fn ease_c(cur: &mut Color, to: Color, dt: f32) -> bool {
            *cur = theme::approach_color(*cur, to, dt);
            if theme::color_settled(*cur, to) {
                *cur = to;
                false
            } else {
                true
            }
        }
        let mut busy = false;

        let frac = ((target as f32 - 35.0) / 40.0).clamp(0.0, 1.0);
        busy |= ease(&mut self.a_arc_frac, frac, dt);
        busy |= ease_c(&mut self.a_arc_lo, arc_lo, dt);
        busy |= ease_c(&mut self.a_arc_hi, arc_hi, dt);
        busy |= ease_c(&mut self.a_glow_bottom, theme::alpha(glow_b, glow_a), dt);

        let shown = if adjusting { target } else { current };
        let big_target = if power {
            theme::temp_color(shown as f32)
        } else {
            theme::text_disabled()
        };
        busy |= ease_c(&mut self.a_big, big_target, dt);
        busy |= ease(&mut self.a_big_num, shown as f32, dt * 2.5);
        busy |= ease(
            &mut self.a_show_target,
            if adjusting { 1.0 } else { 0.0 },
            dt * 2.0,
        );
        busy |= ease(&mut self.a_halo, if adjusting { 0.35 } else { 0.0 }, dt);
        busy |= ease(&mut self.a_off, if power { 0.0 } else { 1.0 }, dt);
        busy |= ease(
            &mut self.a_dim,
            if self.sheet.is_some() { 1.0 } else { 0.0 },
            dt * 1.6,
        );
        busy |= ease(&mut self.a_thumb_hot, 0.0, dt * 3.0);

        if self.sheet != self.sheet_prev {
            self.sheet_t = 0.0;
            self.sheet_prev = self.sheet.clone();
        }
        busy |= ease(
            &mut self.sheet_t,
            if self.sheet.is_some() { 1.0 } else { 0.0 },
            dt * 4.0,
        );

        let sel = self.current_mode();
        for (i, m) in ModeId::ALL.iter().enumerate() {
            let want = if Some(*m) == sel && power { 1.0 } else { 0.0 };
            busy |= ease(&mut self.a_mode_sel[i], want, dt);
        }
        for i in 0..7 {
            busy |= ease(
                &mut self.a_mode_press[i],
                if self.pressed == Some(Hit::Mode(i)) {
                    1.0
                } else {
                    0.0
                },
                dt * 5.0,
            );
        }
        let hover_mode = match self.hover {
            Some(Hit::Mode(i)) if self.sheet.is_none() && self.view == View::Main => Some(i),
            _ => None,
        };
        for i in 0..7 {
            busy |= ease(
                &mut self.a_mode_hover[i],
                if hover_mode == Some(i) { 1.0 } else { 0.0 },
                dt * 3.0,
            );
        }
        if let Some(i) = hover_mode {
            self.tooltip_mode = Some(i);
        }
        busy |= ease(
            &mut self.a_tooltip,
            if hover_mode.is_some() { 1.0 } else { 0.0 },
            dt * 3.5,
        );
        if hover_mode.is_none() && self.a_tooltip <= 0.001 {
            self.tooltip_mode = None;
        }
        busy |= ease(
            &mut self.a_power_press,
            if self.pressed == Some(Hit::Power) {
                1.0
            } else {
                0.0
            },
            dt * 5.0,
        );

        if let Some(d) = self.draft {
            for k in 0..3 {
                busy |= ease(
                    &mut self.sw_anim[k],
                    if d[k].on { 1.0 } else { 0.0 },
                    dt * 2.2,
                );
            }
        }
        if self.sheet.is_some() && self.wheel_drag.is_none() {
            let (ht, mt) = (self.wheel_h.round(), self.wheel_m.round());
            busy |= ease(&mut self.wheel_h, ht, dt * 4.0);
            busy |= ease(&mut self.wheel_m, mt, dt * 4.0);
        }

        let toast_a = match &self.toast {
            Some(t) => (t.age / 0.2).clamp(0.0, 1.0) * ((1.9 - t.age) / 0.3).clamp(0.0, 1.0),
            None => 0.0,
        };
        busy |= ease(&mut self.a_toast, toast_a, dt * 4.0);

        let conn_col = match self.conn() {
            Conn::Connected => theme::online(),
            Conn::Connecting => {
                let pulse = 0.5 + 0.5 * (self.t * std::f32::consts::TAU / 1.1).sin();
                busy = true;
                theme::alpha(theme::connecting(), 0.35 + 0.65 * pulse)
            }
            Conn::Disconnected => theme::danger(),
        };
        busy |= ease_c(&mut self.a_conn, conn_col, dt);

        busy |= self.adjusting() || self.preview_deadline.is_some();
        self.animating = busy;
        if busy {
            self.needs_redraw = true;
        }
        busy
    }

    // ---- Text the ring shows --------------------------------------------------

    /// State line: `(icon, spaced label, colour)`.
    pub fn state_line(&self) -> (crate::icons::Icon, &'static str, Color) {
        match self.heat() {
            Heat::Heating => (
                crate::icons::STATE_HEATING,
                "加 热 中",
                Color::from_rgba8(0xF0, 0xB1, 0x83, 255),
            ),
            Heat::Keep => (
                crate::icons::STATE_KEEP,
                "保 温 中",
                Color::from_rgba8(0x8F, 0xD8, 0xC6, 255),
            ),
            Heat::Standby => (
                crate::icons::STATE_STANDBY,
                "待 机",
                Color::from_rgba8(0x8F, 0xA4, 0xBA, 255),
            ),
            Heat::Off => (
                crate::icons::STATE_STANDBY,
                "已 关 机",
                Color::from_rgba8(0x8F, 0xA4, 0xBA, 255),
            ),
        }
    }

    /// Target line as coloured segments: `(text, colour, is_number)`.
    pub fn target_line(&self) -> Vec<(String, Color, bool)> {
        let sub = Color::from_rgba8(0x7E, 0x90, 0xA6, 255);
        let diff_col = Color::from_rgba8(0x71, 0x85, 0x9C, 255);
        let Some(s) = self.state() else {
            return vec![("—".into(), sub, false)];
        };
        if !s.power {
            return vec![("—".into(), sub, false)];
        }
        if self.current_mode() == Some(ModeId::Reserve) {
            return match self.next_slot() {
                Some((t, temp)) => vec![
                    (
                        format!("{t} ·"),
                        Color::from_rgba8(0xC4, 0xD4, 0xE4, 255),
                        true,
                    ),
                    (format!("{temp}°"), theme::temp_color(temp as f32), true),
                ],
                None => vec![("预约".into(), sub, false)],
            };
        }
        let target = self.target_temp();
        let fixed = self
            .current_mode()
            .map(|m| !m.adjustable())
            .unwrap_or(false);
        let mut out = vec![
            ("目标".into(), sub, false),
            (format!("{target}°"), theme::temp_color(target as f32), true),
        ];
        if fixed {
            out.push(("固定".into(), diff_col, false));
        } else {
            let diff = target as i32 - s.current_temp as i32;
            let suffix = if diff > 0 {
                format!("↑{diff}°")
            } else if diff < 0 {
                format!("↓{}°", -diff)
            } else {
                "✓".into()
            };
            out.push((suffix, diff_col, false));
        }
        out
    }

    /// Hover tooltip for a mode cell: name + temperature. Adjustable
    /// modes show the current target while selected (what you set by
    /// dragging), otherwise the temperature entering the mode writes.
    pub fn mode_tooltip(&self, i: usize) -> String {
        let Some(m) = ModeId::ALL.get(i).copied() else {
            return String::new();
        };
        if m == ModeId::Reserve {
            return match self.next_slot() {
                Some((t, temp)) => format!("预约 · {t} · {temp}℃"),
                None => "预约".into(),
            };
        }
        let temp = if m.adjustable() && self.current_mode() == Some(m) {
            self.target_temp()
        } else {
            m.temp()
        };
        format!("{} · {temp}℃", m.label())
    }

    pub fn toast_text(&self) -> Option<(&str, f32)> {
        self.toast.as_ref().map(|t| (t.text.as_str(), self.a_toast))
    }

    // Sheet helpers used by hit testing.
    pub fn sheet_rect(&self) -> Option<Rect> {
        self.sheet.as_ref().map(|s| {
            let h = match s {
                Sheet::Reserve => 220.0,
                Sheet::Time { .. } => 272.0,
                Sheet::Settings => 172.0,
            };
            let rise = 24.0 * (1.0 - ease_out_back(self.sheet_t.clamp(0.0, 1.0)));
            Rect::new(10.0, PANEL_H - 10.0 - h + rise, PANEL_W - 20.0, h)
        })
    }
}

pub fn ease_out_back(t: f32) -> f32 {
    let c1 = 1.2f32;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

fn mask_phone(p: &str) -> String {
    let s: Vec<char> = p.trim().chars().collect();
    if s.len() == 11 {
        format!(
            "{}****{}",
            s[..3].iter().collect::<String>(),
            s[7..].iter().collect::<String>()
        )
    } else {
        p.to_string()
    }
}

/// Needed by `hit` to resolve the login fields.
impl App {
    pub fn login_fields(&self) -> (Rect, Rect) {
        let fw = PANEL_W - 68.0;
        let fx = (PANEL_W - fw) / 2.0;
        let fy = 64.0 + 58.0 + 16.0 + 20.0 + 6.0 + 12.0 + 30.0;
        (
            Rect::new(fx, fy, fw, 46.0),
            Rect::new(fx, fy + 58.0, fw, 46.0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use heater_core::Action;

    fn test_app() -> App {
        let mut app = App::new(Handle::demo(demo_state("heating"), None));
        app.view = View::Main;
        app
    }

    /// Point on the ring for `temp` (35℃ at 12 o'clock, clockwise).
    fn ring_pos(app: &App, temp: f32) -> Pos {
        let c = app.ring_rect().center();
        let deg = (temp - 35.0) / 40.0 * 360.0;
        let rad = deg.to_radians();
        Pos::new(c.x + theme::RING_R * rad.sin(), c.y - theme::RING_R * rad.cos())
    }

    #[test]
    fn drag_sends_once_on_release_with_final_temp() {
        let mut app = test_app(); // device target 50
        assert!(app.pointer_down(ring_pos(&app, 50.0)));
        for t in [52.0, 55.0, 58.0, 61.0, 64.0, 67.0, 70.0] {
            app.pointer_moved(ring_pos(&app, t));
            assert!(
                app.rt.demo_actions().is_empty(),
                "drag must not send before release"
            );
        }
        assert_eq!(app.target_temp(), 70, "preview follows the pointer");
        app.pointer_up(ring_pos(&app, 70.0));
        assert_eq!(
            app.rt.demo_actions(),
            vec![Action::SetTemp { temp: 70 }],
            "exactly one command, with the final temperature"
        );
    }

    #[test]
    fn drag_back_to_start_sends_nothing() {
        let mut app = test_app();
        app.pointer_down(ring_pos(&app, 50.0));
        app.pointer_moved(ring_pos(&app, 65.0));
        app.pointer_moved(ring_pos(&app, 50.0));
        app.pointer_up(ring_pos(&app, 50.0));
        assert!(app.rt.demo_actions().is_empty());
        assert_eq!(app.target_temp(), 50);
    }

    #[test]
    fn device_push_during_drag_does_not_clobber_preview() {
        let mut app = test_app();
        app.pointer_down(ring_pos(&app, 50.0));
        app.pointer_moved(ring_pos(&app, 65.0));
        // Heater reports something else mid-drag.
        let mut s = app.state().unwrap();
        s.target_temp = 48;
        app.rt.demo_set(s);
        app.tick(0.016);
        assert_eq!(app.target_temp(), 65, "preview survives the push");
        assert!(app.rt.demo_actions().is_empty());
        app.pointer_up(ring_pos(&app, 65.0));
        assert_eq!(app.rt.demo_actions(), vec![Action::SetTemp { temp: 65 }]);
    }

    #[test]
    fn wheel_sends_once_after_scrolling_stops() {
        let mut app = test_app();
        app.cursor = Some(ring_pos(&app, 50.0));
        for _ in 0..5 {
            assert!(app.wheel(-16.0)); // one notch up each
            assert!(app.rt.demo_actions().is_empty());
        }
        assert_eq!(app.target_temp(), 55);
        app.tick(0.5);
        assert!(app.rt.demo_actions().is_empty(), "still within debounce");
        app.tick(0.2);
        assert_eq!(
            app.rt.demo_actions(),
            vec![Action::SetTemp { temp: 55 }],
            "one command after ~600 ms idle"
        );
        app.tick(1.0);
        assert_eq!(app.rt.demo_actions().len(), 1, "and not again");
    }

    #[test]
    fn wheel_back_to_start_sends_nothing() {
        let mut app = test_app();
        app.cursor = Some(ring_pos(&app, 50.0));
        app.wheel(-16.0);
        app.wheel(16.0);
        app.tick(1.0);
        assert!(app.rt.demo_actions().is_empty());
    }

    fn time_picker_app() -> App {
        let mut app = test_app();
        app.sheet = Some(Sheet::Time {
            slot: 0,
            pick: TimeOfDay { hour: 11, minute: 56 },
        });
        app.sheet_t = 1.0;
        app.wheel_h = 11.0;
        app.wheel_m = 56.0;
        app
    }

    #[test]
    fn dragging_hour_column_leaves_minute_alone() {
        let mut app = time_picker_app();
        let sheet = app.sheet_rect().unwrap();
        let (hour_r, _) = hit::wheel_rects(sheet);
        let start = hour_r.center();
        assert!(app.pointer_down(start));
        // Drag up two rows: hour 11 -> 13, minute must stay 56.
        app.pointer_moved(Pos::new(start.x, start.y - 76.0));
        assert_eq!(app.wheel_h, 13.0);
        assert_eq!(app.wheel_m, 56.0, "minute column must not follow");
        app.pointer_up(Pos::new(start.x, start.y - 76.0));
        assert_eq!(app.wheel_m, 56.0);
    }

    #[test]
    fn dragging_minute_column_leaves_hour_alone() {
        let mut app = time_picker_app();
        let sheet = app.sheet_rect().unwrap();
        let (_, min_r) = hit::wheel_rects(sheet);
        let start = min_r.center();
        assert!(app.pointer_down(start));
        // Drag down one row: minute 56 -> 55, hour must stay 11.
        app.pointer_moved(Pos::new(start.x, start.y + 38.0));
        assert_eq!(app.wheel_m, 55.0);
        assert_eq!(app.wheel_h, 11.0, "hour column must not follow");
        app.pointer_up(Pos::new(start.x, start.y + 38.0));
        assert_eq!(app.wheel_h, 11.0);
    }

    #[test]
    fn mode_tooltip_shows_name_and_temp() {
        let app = test_app(); // 普通 selected, target 50
        assert_eq!(app.mode_tooltip(0), "普通 · 50℃");
        assert_eq!(app.mode_tooltip(1), "瀑布洗 · 80℃");
        assert_eq!(app.mode_tooltip(2), "速热洗 · 42℃");
        assert_eq!(app.mode_tooltip(4), "省电浴 · 45℃");
        assert!(app.mode_tooltip(6).starts_with("预约"));
    }
}

