//! BYD DiLink vehicle signal layer.
//!
//! The desktop talks to the car only through [`model::VehicleState`] fed by a
//! [`VehicleSource`]. Two sources exist:
//!
//! * [`mock::MockSource`] – a physics-ish simulator used on the PC for UI work
//!   and demos (drive cycle, charging, AC, doors, tires).
//! * [`byd::AdbSource`] – reads real signals from a DiLink head unit through
//!   `service call autoservice <tx> i32 <device> i32 <feature-id>`
//!   (see [`byd::signals_for`] for the address table and its provenance).

pub mod byd;
pub mod mock;
pub mod model;

pub use model::*;

/// Commands the desktop can send towards the car (AC, charging, doors…).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ControlCommand {
    /// 主驾/副驾温度 ±0.5 ℃.
    TempDelta { passenger: bool, delta: f32 },
    /// 风量 ±1 档 (0–7).
    FanDelta(i8),
    ToggleAc,
    ToggleAuto,
    ToggleRecirc,
    ToggleDefrost,
    /// 座椅加热 0–3 档.
    SeatHeatDelta { passenger: bool, delta: i8 },
    /// 保电：智能保电 ↔ 强制保电。
    ToggleSocForced,
    /// 保电：电量保持目标 ±5%（25–70）。
    SocTargetDelta(f32),
    /// 天窗开度 ±（0–100）
    SunroofDelta(f32),
    /// 遮阳帘开度 ±（0–100）
    SunshadeDelta(f32),
    /// 后备箱 开/关（开启前 UI 要二次确认）
    ToggleTrunk,
    /// 演示用：插枪/拔枪。
    ToggleCharging,
    /// 演示用：主驾车门。
    ToggleDriverDoor,
}

/// A live source of vehicle state.
pub trait VehicleSource {
    /// Advance the source by `dt` seconds and return the latest snapshot.
    fn poll(&mut self, dt: f32) -> VehicleState;
    /// Apply a user control (may be a no-op on read-only sources).
    fn control(&mut self, _cmd: ControlCommand) {}
    /// Human readable name shown in the UI ("模拟数据", "ADB · CAN").
    fn source_name(&self) -> String;
    /// Whether the source currently has live data.
    fn online(&self) -> bool {
        true
    }
}
