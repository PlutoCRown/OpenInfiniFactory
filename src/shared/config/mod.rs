use bevy::prelude::*;
use ron::ser::PrettyConfig;
use serde::{Deserialize, Serialize};

use crate::shared::i18n::Language;
use crate::shared::persistent_storage;

include!("game_config.rs");
include!("virtual_controls.rs");
include!("keys.rs");
include!("io.rs");

/// 设置页与配置读取共用的缩放范围。
pub const UI_SCALE_MIN: f32 = 0.5;
/// 三维画面允许的最低分辨倍率。
pub const MIN_RENDER_SCALE: f32 = 0.5;
/// UI 缩放的上限。
pub const UI_SCALE_MAX: f32 = 3.0;
/// 重力倍率的下限。
pub const GRAVITY_SCALE_MIN: f32 = 1.0;
/// 重力倍率的上限。
pub const GRAVITY_SCALE_MAX: f32 = 2.0;
/// 鼠标灵敏度的下限。
pub const MOUSE_SENSITIVITY_MIN: f32 = 0.5;
/// 鼠标灵敏度的上限。
pub const MOUSE_SENSITIVITY_MAX: f32 = 2.0;
