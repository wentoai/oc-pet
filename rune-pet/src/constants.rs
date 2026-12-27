// 全局尺寸与协议常量
pub(crate) const BUBBLE_W: f32 = 380.0;
pub(crate) const BUBBLE_H: f32 = 200.0;
pub(crate) const SETTINGS_W: f32 = 920.0;
pub(crate) const SETTINGS_H: f32 = 650.0;
pub(crate) const PANEL_W: f32 = 480.0;
pub(crate) const PANEL_H: f32 = 560.0;
pub(crate) const DEFAULT_PET_SIZE: f32 = 462.0;

// 命中盒（与原版 HIT_BOX / 640×360 舞台同源）：只有角色身体所在矩形可交互，其余透明区域点击穿透。
pub(crate) const HIT_X0: f64 = 200.0 / 640.0;
pub(crate) const HIT_Y0: f64 = 50.0 / 360.0;
pub(crate) const HIT_X1: f64 = 440.0 / 640.0;
pub(crate) const HIT_Y1: f64 = 335.0 / 360.0;
pub(crate) const MIN_REACHABLE_PX: f64 = 24.0;

pub(crate) const ROUTE: &str = "/dsh-pet-7340";
