//! Vehicle data model shared by every signal source and the UI.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gear {
    P,
    R,
    N,
    D,
}

impl Gear {
    pub fn as_str(self) -> &'static str {
        match self {
            Gear::P => "P",
            Gear::R => "R",
            Gear::N => "N",
            Gear::D => "D",
        }
    }
}

impl Default for Gear {
    fn default() -> Self {
        Gear::P
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Doors {
    pub fl: bool,
    pub fr: bool,
    pub rl: bool,
    pub rr: bool,
    pub trunk: bool,
    pub hood: bool,
}

impl Doors {
    /// Order: 主驾, 副驾, 左后, 右后, 后备箱, 前舱盖.
    pub fn as_array(&self) -> [bool; 6] {
        [self.fl, self.fr, self.rl, self.rr, self.trunk, self.hood]
    }
    pub fn any_open(&self) -> bool {
        self.as_array().iter().any(|d| *d)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AcState {
    pub on: bool,
    pub temp_driver: f32,
    pub temp_passenger: f32,
    /// 0–7
    pub fan: u8,
    pub auto: bool,
    pub recirc: bool,
    /// 0–3
    pub seat_heat_driver: u8,
    pub seat_heat_passenger: u8,
    pub defrost: bool,
}

impl Default for AcState {
    fn default() -> Self {
        Self {
            on: true,
            temp_driver: 22.0,
            temp_passenger: 22.5,
            fan: 3,
            auto: true,
            recirc: true,
            seat_heat_driver: 0,
            seat_heat_passenger: 0,
            defrost: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Tire {
    pub pressure_bar: f32,
    pub temp_c: f32,
}

impl Default for Tire {
    fn default() -> Self {
        Self {
            pressure_bar: 2.4,
            temp_c: 26.0,
        }
    }
}

/// Order: 左前, 右前, 左后, 右后.
pub type Tires = [Tire; 4];

#[derive(Clone, Debug)]
pub struct VehicleState {
    // ---- 电池 / 续航 ----
    pub soc: f32,
    pub range_km: f32,
    pub battery_kwh_remaining: f32,
    pub battery_kwh_total: f32,
    pub battery_temp_c: f32,
    pub charging: bool,
    pub charge_power_kw: f32,
    pub fuel_pct: f32,
    pub fuel_range_km: f32,
    // ---- 行驶 ----
    pub gear: Gear,
    pub speed_kmh: f32,
    /// 瞬时功率，正=放电、负=回收。
    pub power_kw: f32,
    pub odometer_km: f32,
    pub trip_km: f32,
    pub trip_min: f32,
    pub trip_kwh: f32,
    pub avg_elec_kwh100: f32,
    pub instant_elec_kwh100: f32,
    pub ev_km_total: f32,
    pub hev_km_total: f32,
    // ---- 保电（DM-i 能量管理）----
    /// false = 智能保电，true = 强制保电
    pub soc_hold_forced: bool,
    /// 电量保持目标 SOC %（25–70）
    pub soc_hold_target: f32,
    // ---- 环境 ----
    pub outside_temp_c: f32,
    // ---- 车身 ----
    pub ac: AcState,
    pub doors: Doors,
    /// 左前, 右前, 左后, 右后 车窗开度 0–100 %.
    pub windows: [f32; 4],
    /// 天窗开度 0–100 %
    pub sunroof: f32,
    /// 遮阳帘开度 0–100 %
    pub sunshade: f32,
    pub tires: Tires,
    // ---- 能耗历史（周一…周日）----
    pub week_elec_kwh100: [f32; 7],
    pub week_km: [f32; 7],
    /// 燃油/电量等字段是否为真实值（纯电/未读到该信号时为 false）。
    pub fuel_valid: bool,
    pub battery_kwh_valid: bool,
    // ---- 元信息 ----
    pub data_valid: bool,
}

impl Default for VehicleState {
    fn default() -> Self {
        Self {
            fuel_valid: true,
            battery_kwh_valid: true,
            soc: 68.0,
            range_km: 75.0,
            battery_kwh_remaining: 12.4,
            battery_kwh_total: 18.3,
            battery_temp_c: 21.5,
            charging: false,
            charge_power_kw: 0.0,
            fuel_pct: 62.0,
            fuel_range_km: 612.0,
            gear: Gear::P,
            speed_kmh: 0.0,
            power_kw: 0.0,
            odometer_km: 12486.0,
            trip_km: 32.4,
            trip_min: 47.0,
            trip_kwh: 4.52,
            avg_elec_kwh100: 13.9,
            instant_elec_kwh100: 0.0,
            ev_km_total: 9860.0,
            hev_km_total: 2626.0,
            soc_hold_forced: false,
            soc_hold_target: 25.0,
            outside_temp_c: 18.0,
            ac: AcState::default(),
            doors: Doors::default(),
            windows: [0.0; 4],
            sunroof: 0.0,
            sunshade: 0.0,
            tires: [
                Tire { pressure_bar: 2.42, temp_c: 25.0 },
                Tire { pressure_bar: 2.40, temp_c: 25.5 },
                Tire { pressure_bar: 2.36, temp_c: 24.5 },
                Tire { pressure_bar: 2.38, temp_c: 24.8 },
            ],
            week_elec_kwh100: [14.2, 13.1, 15.6, 11.8, 13.4, 12.9, 13.9],
            week_km: [42.0, 36.5, 51.2, 28.4, 39.8, 44.1, 32.4],
            data_valid: true,
        }
    }
}

impl VehicleState {
    pub fn total_range_km(&self) -> f32 {
        self.range_km + self.fuel_range_km
    }

    pub fn soc_color_hint(&self) -> SocLevel {
        if self.soc <= 15.0 {
            SocLevel::Low
        } else if self.soc <= 30.0 {
            SocLevel::Mid
        } else {
            SocLevel::Ok
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SocLevel {
    Ok,
    Mid,
    Low,
}
