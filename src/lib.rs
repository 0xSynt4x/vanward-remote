//! heater-remote: a minimal remote for the Vanward E60-A7Pro-33 water
//! heater. Pure Rust, CPU-rendered (winit + softbuffer + tiny-skia).
//!
//! This library holds the two device-facing layers so that the GUI binary
//! (`heater-desktop`) and the diagnostic binary (`probe`) share them:
//!
//! * [`core`] — the protocol: login, device list, HTTP writes, WebSocket
//!   frame codec, the two register layouts, mode table.
//! * [`runtime`] — the connection: a worker thread that owns the socket,
//!   optimistic updates with device confirmation and rollback, the
//!   diagnostic log.
//!
//! The UI itself lives in the binaries (`src/main.rs` and its modules).

pub mod core;
pub mod runtime;
