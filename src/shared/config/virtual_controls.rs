/// 虚拟遥感单个控件相对固定锚点的偏移与缩放
///
/// `offset_*` / 基准尺寸以 [`VIRTUAL_LAYOUT_REF_EDGE`] 为参考短边存档；
/// 运行时用 `Val::VMin` 按视口短边比例显示（与 DPI / window.scale_factor 无关）。
/// 竖屏时短边是宽，控件会随短边变小。
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct VirtualControlTransform {
    pub offset_x: f32,
    pub offset_y: f32,
    pub scale: f32,
}

/// 遥感布局存档参考短边（逻辑单位；`ref_px / 720 * 100%` → VMin）
pub const VIRTUAL_LAYOUT_REF_EDGE: f32 = 720.0;

impl VirtualControlTransform {
    pub const fn new(offset_x: f32, offset_y: f32, scale: f32) -> Self {
        Self {
            offset_x,
            offset_y,
            scale,
        }
    }
}

/// 控件布局、锚点、显示名、短标签和参考尺寸由同一张表生成，配置字段继续使用蛇形命名。
macro_rules! virtual_controls {
    ($($(#[$attr:meta])* $id:ident @ $anchor:ident ($x:literal, $y:literal, $scale:literal) => $key:literal, $short:literal, $size:literal),* $(,)?) => { paste::paste! {
        /// 虚拟控件布局只保存偏移和缩放。
        #[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
        pub struct VirtualControlsLayout { $($(#[$attr])* pub [<$id:snake>]: VirtualControlTransform),* }

        impl Default for VirtualControlsLayout {
            /// 旧布局缺少新控件时沿用默认值。
            fn default() -> Self { Self::DEFAULT }
        }

        impl VirtualControlsLayout {
            /// 初始触控位置，以参考短边为单位。
            pub const DEFAULT: Self = Self {
                $([<$id:snake>]: VirtualControlTransform::new($x, $y, $scale)),*
            };

            /// 读取控件相对于锚点的变换。
            pub fn transform(&self, id: VirtualControlId) -> VirtualControlTransform {
                match id { $(VirtualControlId::$id => self.[<$id:snake>]),* }
            }

            /// 保存布局编辑器中修改的变换。
            pub fn set_transform(&mut self, id: VirtualControlId, transform: VirtualControlTransform) {
                match id { $(VirtualControlId::$id => self.[<$id:snake>] = transform),* }
            }
        }

        /// 控件标识决定固定锚点和翻译键。
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
        pub enum VirtualControlId { $($id),* }

        impl VirtualControlId {
            /// 按布局编辑器中的顺序列出全部控件。
            pub const ALL: &[Self] = &[$(Self::$id),*];
            /// 返回控件的固定屏幕锚点。
            pub fn anchor(self) -> VirtualControlAnchor {
                match self { $(Self::$id => VirtualControlAnchor::$anchor),* }
            }
            /// 返回按钮上的短标签和参考边长，游玩和布局预览共用。
            pub fn appearance(self) -> (&'static str, f32) {
                match self { $(Self::$id => ($short, $size)),* }
            }
            /// 返回控件名称的翻译键。
            pub fn label_key(self) -> &'static str {
                match self { $(Self::$id => $key),* }
            }
        }
    }};
}

// 位置和缩放保留玩家手调布局，模拟开始与暂停共用位置。
virtual_controls! {
    Joystick @ BottomLeft (75.1875, 75.1875, 1.8123217) => "virtual.joystick", "", 120.0,
    Jump @ BottomRight (41.4327, 242.987, 1.4673486) => "action.jump_or_fly_up", "virtual.short.jump", 72.0,
    Place @ BottomRight (174.2844, 160.9637, 1.4673486) => "action.place", "virtual.short.place", 72.0,
    Delete @ BottomRight (247.7921, 23.2175, 1.4673486) => "action.delete", "virtual.short.delete", 72.0,
    Pause @ TopRight (24.0, 24.0, 1.5) => "action.pause", "virtual.short.pause", 56.0,
    Simulate @ TopRight (110.0, 24.0, 1.5) => "action.simulate", "virtual.short.simulate", 56.0,
    SimPause @ TopRight (110.0, 24.0, 1.5) => "virtual.sim_pause", "virtual.short.sim_pause", 56.0,
    SimFast @ TopRight (196.0, 24.0, 1.5) => "action.simulation_fast", "virtual.short.sim_fast", 56.0,
    SimStep @ TopRight (282.0, 24.0, 1.5) => "action.simulation_step", "virtual.short.sim_step", 56.0,
    Rotate @ TopRightColumn (24.0, 196.0, 1.5) => "action.rotate_or_rollback", "R", 56.0,
    Alternate @ TopRightColumn (24.0, 110.0, 1.5) => "action.alternate", "C", 56.0,
    #[serde(default = "default_virtual_inventory")] Inventory @ TopRightColumn (24.0, 282.0, 1.5) => "action.inventory", "E", 56.0,
    #[serde(default = "default_virtual_pick")] Pick @ BottomCenter (150.0, 282.0, 1.5) => "action.pick", "virtual.short.pick", 72.0,
    BlockConfig @ BottomCenter (58.625, 268.75, 1.5) => "virtual.block_config", "virtual.short.config", 56.0,
}

/// 仅旧布局缺少的背包按钮使用默认位置。
fn default_virtual_inventory() -> VirtualControlTransform {
    VirtualControlsLayout::DEFAULT.inventory
}

/// 仅旧布局缺少的选取按钮使用默认位置。
fn default_virtual_pick() -> VirtualControlTransform {
    VirtualControlsLayout::DEFAULT.pick
}

/// 虚拟控件屏幕锚点（不可在设置中更改）
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VirtualControlAnchor {
    BottomLeft,
    BottomRight,
    TopRight,
    TopRightColumn,
    BottomCenter,
}
