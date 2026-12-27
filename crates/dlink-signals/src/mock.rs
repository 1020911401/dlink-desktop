//! Simulated Song Pro DM-i (18.3 kWh / 110 km EV) used for UI work on the PC.

use crate::model::*;
use crate::{ControlCommand, VehicleSource};

/// One real second advances the simulated car by this many seconds of driving.
const SIM_SPEEDUP: f32 = 6.0;
/// 演示用的能耗放大系数：让电量在几分钟内就能看出变化（真实比例下 1% ≈ 10 km 行驶）。
const DEMO_ENERGY_GAIN: f32 = 4.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Parked,
    Accelerating,
    Cruising,
    Decelerating,
}

pub struct MockSource {
    st: VehicleState,
    t: f32,
    phase: Phase,
    phase_t: f32,
    /// Rolling drive-cycle target speed (km/h).
    target_speed: f32,
    battery_capacity_kwh: f32,
    ev_range_full_km: f32,
    /// Cumulative kWh since last full charge, so SOC follows energy drawn.
    energy_used_kwh: f32,
    pub sim_seconds: f32,
}

impl MockSource {
    pub fn new() -> Self {
        Self {
            st: VehicleState::default(),
            t: 0.0,
            phase: Phase::Parked,
            phase_t: 0.0,
            target_speed: 0.0,
            battery_capacity_kwh: 18.3,
            ev_range_full_km: 110.0,
            // 默认 SOC 68 % ⇒ 已用电量 = 容量 × 32 %.
            energy_used_kwh: 18.3 * 0.32,
            sim_seconds: 0.0,
        }
    }

    /// Fast-forward the simulation (used by `--sim <seconds>` for screenshots).
    pub fn advance(&mut self, seconds: f32) {
        let mut left = seconds;
        while left > 0.0 {
            let dt = left.min(0.25);
            self.poll(dt);
            left -= dt;
        }
    }

    fn step_cycle(&mut self, dt: f32) {
        self.phase_t += dt;
        match self.phase {
            Phase::Parked => {
                self.target_speed = 0.0;
                if self.phase_t > 4.0 {
                    self.phase = Phase::Accelerating;
                    self.phase_t = 0.0;
                }
            }
            Phase::Accelerating => {
                self.target_speed = 62.0;
                if self.phase_t > 9.0 {
                    self.phase = Phase::Cruising;
                    self.phase_t = 0.0;
                }
            }
            Phase::Cruising => {
                // Gentle sway around 58 km/h.
                self.target_speed = 58.0 + 4.0 * (self.t * 0.35).sin();
                if self.phase_t > 20.0 {
                    self.phase = Phase::Decelerating;
                    self.phase_t = 0.0;
                }
            }
            Phase::Decelerating => {
                self.target_speed = 0.0;
                if self.st.speed_kmh <= 1.0 || self.phase_t > 8.0 {
                    self.phase = Phase::Parked;
                    self.phase_t = 0.0;
                }
            }
        }

        // First order speed tracking.
        let accel_rate = if self.target_speed > self.st.speed_kmh { 9.0 } else { 12.0 };
        let dv = (self.target_speed - self.st.speed_kmh).clamp(-accel_rate * dt, accel_rate * dt);
        let speed = (self.st.speed_kmh + dv).max(0.0);
        let accel_kmh_s = dv / dt.max(1e-3);

        self.st.speed_kmh = speed;
        self.st.gear = if speed > 0.5 {
            Gear::D
        } else if self.phase == Phase::Parked {
            Gear::P
        } else {
            Gear::D
        };

        // Power: aero + rolling + inertia. Tuned to read like a DM-i in EV mode
        // (~12 kWh/100 km at 60 km/h, ~40 kW while accelerating).
        let v = speed;
        let a_mps2 = accel_kmh_s / 3.6;
        let v_mps = v / 3.6;
        let inertia_kw = a_mps2 * v_mps * 1700.0 / 1000.0 * 1.05;
        let cruise_kw = if v > 0.5 { 0.8 + 0.0013 * v * v + 0.03 * v } else { 0.4 };
        let power = if accel_kmh_s < -0.3 {
            (inertia_kw * 0.55).max(-30.0)
        } else {
            inertia_kw + cruise_kw
        };
        self.st.power_kw = power;
        self.st.instant_elec_kwh100 = if v > 3.0 { (power / v * 100.0).clamp(-40.0, 60.0) } else { 0.0 };

        // Energy bookkeeping (only while actually driving). `dt` is already simulated seconds.
        let dt_sim = dt;
        if v > 0.5 || self.st.power_kw.abs() > 0.5 {
            // 真实耗电（用于行程统计 / 平均电耗），SOC 用放大系数让演示可见变化。
            let real_kwh = (self.st.power_kw * dt_sim / 3600.0).max(-2.0);
            let used_kwh = real_kwh * DEMO_ENERGY_GAIN;
            self.energy_used_kwh = (self.energy_used_kwh + used_kwh).max(0.0);
            let dist_km = v * dt_sim / 3600.0;
            self.st.trip_km += dist_km;
            self.st.odometer_km += dist_km;
            self.st.ev_km_total += dist_km;
            self.st.trip_min += dt_sim / 60.0;
            self.st.trip_kwh += real_kwh.max(0.0);
            if self.st.trip_km > 0.01 {
                self.st.avg_elec_kwh100 = self.st.trip_kwh / self.st.trip_km * 100.0;
            }
            if let Some(last) = self.st.week_elec_kwh100.last_mut() {
                *last = self.st.avg_elec_kwh100;
            }
            if let Some(last) = self.st.week_km.last_mut() {
                *last = self.st.trip_km;
            }
        }
        self.st.week_elec_kwh100[6] = self.st.avg_elec_kwh100;
        self.st.week_km[6] = self.st.trip_km;
    }

    fn step_battery(&mut self, dt: f32) {
        if self.st.charging {
            // 6.6 kW AC: about 1 % every 100 s of simulated time (fast-forwarded below).
            let kwh_per_s = self.st.charge_power_kw / 3600.0;
            self.energy_used_kwh = (self.energy_used_kwh - kwh_per_s * dt).max(0.0);
            self.st.battery_temp_c = (self.st.battery_temp_c + 0.02 * dt).min(34.0);
        } else {
            self.st.charge_power_kw = 0.0;
            self.st.battery_temp_c += (21.5 - self.st.battery_temp_c) * 0.01 * dt;
            // 强制保电：电量低于目标时发动机发电补电（DM-i 行为，演示按 0.012 kWh/s 回补）
            if self.st.soc_hold_forced && self.st.soc < self.st.soc_hold_target {
                self.energy_used_kwh = (self.energy_used_kwh - 0.006 * dt).max(0.0);
            }
        }
        let soc = (100.0 - self.energy_used_kwh / self.battery_capacity_kwh * 100.0).clamp(0.0, 100.0);
        self.st.soc = soc;
        self.st.battery_kwh_remaining = self.battery_capacity_kwh * soc / 100.0;
        self.st.range_km = self.ev_range_full_km * soc / 100.0 * 1.0;
        // Weak correlation of tire pressure / temp with driving.
        let heat = (self.st.power_kw.max(0.0) / 40.0).min(1.5);
        for (i, tire) in self.st.tires.iter_mut().enumerate() {
            let base_p = [2.42, 2.40, 2.36, 2.38][i];
            let base_t = [25.0, 25.5, 24.5, 24.8][i];
            let target_p = base_p + 0.02 * heat;
            let target_t = base_t + 5.0 * heat;
            tire.pressure_bar += (target_p - tire.pressure_bar) * 0.02 * dt;
            tire.temp_c += (target_t - tire.temp_c) * 0.02 * dt;
        }
    }
}

impl Default for MockSource {
    fn default() -> Self {
        Self::new()
    }
}

impl VehicleSource for MockSource {
    fn poll(&mut self, dt: f32) -> VehicleState {
        self.sim_seconds += dt;
        self.t += dt;
        // 模拟时间加速：1 秒真实时间 ≈ SIM_SPEEDUP 秒行车；充电时再快 10 倍。
        let sim_dt = if self.st.charging { dt * SIM_SPEEDUP * 10.0 } else { dt * SIM_SPEEDUP };
        if self.st.charging {
            // 插枪充电时不行驶。
            self.st.speed_kmh = 0.0;
            self.st.power_kw = 0.0;
            self.st.gear = Gear::P;
            self.st.instant_elec_kwh100 = 0.0;
        } else {
            self.step_cycle(sim_dt);
        }
        self.step_battery(sim_dt);
        if self.st.charging && self.st.soc >= 100.0 {
            self.st.charging = false;
            self.st.charge_power_kw = 0.0;
        }
        self.st.outside_temp_c = 18.0 + 0.4 * (self.t * 0.05).sin();
        self.st.data_valid = true;
        self.st.clone()
    }

    fn control(&mut self, cmd: ControlCommand) {
        let ac = &mut self.st.ac;
        match cmd {
            ControlCommand::TempDelta { passenger, delta } => {
                let t = if passenger { &mut ac.temp_passenger } else { &mut ac.temp_driver };
                *t = (*t + delta).clamp(16.0, 32.0);
                ac.auto = false;
            }
            ControlCommand::FanDelta(d) => {
                let fan = i16::from(ac.fan) + i16::from(d);
                ac.fan = fan.clamp(0, 7) as u8;
                ac.on = ac.fan > 0 || ac.on;
                ac.auto = false;
            }
            ControlCommand::ToggleAc => {
                ac.on = !ac.on;
                if ac.on && ac.fan == 0 {
                    ac.fan = 1;
                }
            }
            ControlCommand::ToggleAuto => {
                ac.auto = !ac.auto;
                if ac.auto {
                    ac.on = true;
                }
            }
            ControlCommand::ToggleRecirc => ac.recirc = !ac.recirc,
            ControlCommand::ToggleDefrost => ac.defrost = !ac.defrost,
            ControlCommand::SeatHeatDelta { passenger, delta } => {
                let h = if passenger { &mut ac.seat_heat_passenger } else { &mut ac.seat_heat_driver };
                let v = i16::from(*h) + i16::from(delta);
                *h = v.clamp(0, 3) as u8;
            }
            ControlCommand::SunroofDelta(d) => {
                self.st.sunroof = (self.st.sunroof + d).clamp(0.0, 100.0);
            }
            ControlCommand::SunshadeDelta(d) => {
                self.st.sunshade = (self.st.sunshade + d).clamp(0.0, 100.0);
            }
            ControlCommand::ToggleTrunk => {
                self.st.doors.trunk = !self.st.doors.trunk;
            }
            ControlCommand::ToggleSocForced => {
                self.st.soc_hold_forced = !self.st.soc_hold_forced;
            }
            ControlCommand::SocTargetDelta(d) => {
                self.st.soc_hold_target = ((self.st.soc_hold_target + d) / 5.0).round() * 5.0;
                self.st.soc_hold_target = self.st.soc_hold_target.clamp(25.0, 70.0);
            }
            ControlCommand::ToggleCharging => {
                self.st.charging = !self.st.charging;
                self.st.charge_power_kw = if self.st.charging { 6.6 } else { 0.0 };
                if self.st.charging {
                    self.st.gear = Gear::P;
                }
            }
            ControlCommand::ToggleDriverDoor => {
                self.st.doors.fl = !self.st.doors.fl;
            }
        }
    }

    fn source_name(&self) -> String {
        "模拟数据 · Song Pro DM-i".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_cycle_moves_and_drains() {
        let mut m = MockSource::new();
        m.advance(20.0);
        assert!(m.st.speed_kmh > 5.0, "speed {}", m.st.speed_kmh);
        assert_eq!(m.st.gear, Gear::D);
        assert!(m.st.trip_km > 32.4);
        let soc_after_drive = m.st.soc;
        assert!(soc_after_drive < 68.0);
    }

    #[test]
    fn charging_raises_soc() {
        let mut m = MockSource::new();
        let before = m.st.soc;
        m.control(ControlCommand::ToggleCharging);
        m.advance(30.0);
        assert!(m.st.soc > before + 0.5, "{} -> {}", before, m.st.soc);
        m.control(ControlCommand::ToggleCharging);
        m.advance(2.0);
        assert!(!m.st.charging);
        assert_eq!(m.st.charge_power_kw, 0.0);
    }

    #[test]
    fn ac_controls_clamp() {
        let mut m = MockSource::new();
        m.control(ControlCommand::TempDelta { passenger: false, delta: 1.0 });
        assert!((m.st.ac.temp_driver - 23.0).abs() < 1e-4);
        for _ in 0..40 {
            m.control(ControlCommand::FanDelta(1));
        }
        assert_eq!(m.st.ac.fan, 7);
        for _ in 0..40 {
            m.control(ControlCommand::FanDelta(-1));
        }
        assert_eq!(m.st.ac.fan, 0);
        for _ in 0..9 {
            m.control(ControlCommand::SeatHeatDelta { passenger: false, delta: 1 });
        }
        assert_eq!(m.st.ac.seat_heat_driver, 3);
    }
}
