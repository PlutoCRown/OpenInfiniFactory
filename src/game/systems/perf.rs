use std::fmt::Write;
use std::time::Duration;

use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use bevy::ui::UiSystems;

use crate::game::schedule::GameSet;
use bevy::camera::visibility::VisibilitySystems as VisibilityStage;
use bevy::light::SimulationLightSystems as LightStage;

/// 在同一张表声明计时名称、采样顺序和调度依赖。
macro_rules! perf_scopes {
    ($($name:ident $label:literal $schedule:ident { $($constraints:tt)* })*) => {
        /// 每个枚举值直接对应采样数组下标。
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, SystemSet)]
        pub enum PerfScope { $($name),* }

        impl PerfScope {
            /// 调试面板和 HTTP 按同一顺序展示耗时。
            pub const ORDER: &'static [Self] = &[$(Self::$name),*];
            /// 返回阶段在性能报告中的标题。
            pub fn label(self) -> &'static str {
                match self {$(Self::$name => $label),*}
            }
        }

        /// 将每段耗时记在其结束标记之前。
        fn register_markers(app: &mut App) {
            $(app.add_systems($schedule,
                (|mut perf: ResMut<PerfStats>| perf.advance(PerfScope::$name))
                    .in_set(PerfScope::$name) $($constraints)*
            );)*
        }
    }
}

perf_scopes! {
    PreUpdate "PreUpdate" PreUpdate { .after(UiSystems::Focus) }
    PreUpdateRest "PreUpdate rest" Update { .after(GameSet::PreUpdateRest).before(GameSet::VirtualRemote) }
    VirtualRemote "Virtual remote" Update { .after(GameSet::VirtualRemote).before(GameSet::InputGather) }
    InputGather "Input gather" Update { .after(GameSet::InputGather).before(GameSet::PlayerMove) }
    PlayerMove "Player move" Update { .after(GameSet::PlayerMove).before(GameSet::Hover) }
    Hover "Hover" Update { .after(GameSet::Hover).before(GameSet::Placement) }
    Placement "Placement" Update { .after(GameSet::Placement).before(GameSet::Menus) }
    Menus "Menus" Update { .after(GameSet::Menus).before(GameSet::Session) }
    Simulation "Simulation" Update { .after(GameSet::Presentation).before(GameSet::View) }
    View "View" Update { .after(GameSet::View).before(GameSet::Animation) }
    Animation "Animation" Update { .after(GameSet::Animation).before(GameSet::UiInventory) }
    UiInventory "UI/Inv" Update { .after(GameSet::UiInventory).before(GameSet::UiStatus) }
    UiStatus "UI/Status" Update { .after(GameSet::UiStatus).before(GameSet::UiChrome) }
    UiChrome "UI/Chrome" Update { .after(GameSet::UiChrome).before(GameSet::UiFeat) }
    UiFeat "UI/Feat" Update { .after(GameSet::UiFeat).before(GameSet::Debug) }
    Debug "Debug" Update { .after(GameSet::Debug) }
    PostUpdateStart "Update tail" PostUpdate { .before(UiSystems::Prepare) }
    PostUiPrepare "Post/UI prep" PostUpdate { .after(UiSystems::Prepare).before(UiSystems::Layout) }
    PostUpdateUi "Post/UI layout" PostUpdate { .after(UiSystems::Layout).before(UiSystems::PostLayout) }
    PostUiPost "Post/UI post" PostUpdate { .after(UiSystems::PostLayout) }
    PostUpdateTransform "Post/Transform" PostUpdate {
        .after(TransformSystems::Propagate).before(VisibilityStage::UpdateFrusta)
    }
    PostVisPrep "Post/Vis prep" PostUpdate {
        .after(VisibilityStage::UpdateFrusta).after(VisibilityStage::CalculateBounds)
        .after(VisibilityStage::VisibilityPropagate).before(VisibilityStage::CheckVisibility)
    }
    PostVisCheck "Post/Vis check" PostUpdate {
        .after(VisibilityStage::CheckVisibility).before(LightStage::AssignLightsToClusters)
        .before(LightStage::UpdateLightFrusta).before(LightStage::CheckLightVisibility)
    }
    PostVisLights "Post/Vis lights" PostUpdate {
        .after(LightStage::CheckLightVisibility).before(VisibilityStage::MarkNewlyHiddenEntitiesInvisible)
    }
    PostVisDone "Post/Vis done" PostUpdate { .after(VisibilityStage::MarkNewlyHiddenEntitiesInvisible) }
    Last "Last" Last { .before(finish_perf_frame) }
}

/// 当前帧的时间标记、调度阶段与汇总采样。
#[derive(Resource)]
pub struct PerfStats {
    frame_started: Instant,
    last_main_finished: Option<Instant>,
    mark: Instant,
    scopes: [SmoothedMs; PerfScope::ORDER.len()],
    frame_ms: SmoothedMs,
    main_ms: SmoothedMs,
    main_other_ms: SmoothedMs,
    render_other_ms: SmoothedMs,
    render_gap_ms: SmoothedMs,
}

impl Default for PerfStats {
    /// 各阶段的计时起点取自同一次读钟。
    fn default() -> Self {
        let now = Instant::now();
        Self {
            frame_started: now,
            last_main_finished: None,
            mark: now,
            scopes: [SmoothedMs::default(); PerfScope::ORDER.len()],
            frame_ms: SmoothedMs::default(),
            main_ms: SmoothedMs::default(),
            main_other_ms: SmoothedMs::default(),
            render_other_ms: SmoothedMs::default(),
            render_gap_ms: SmoothedMs::default(),
        }
    }
}

impl PerfStats {
    /// 整帧耗时。
    pub fn frame_ms(&self) -> f64 {
        self.frame_ms.value()
    }

    /// 主线程耗时。
    pub fn main_ms(&self) -> f64 {
        self.main_ms.value()
    }

    /// 未归入调度阶段的主线程耗时。
    pub fn main_other_ms(&self) -> f64 {
        self.main_other_ms.value()
    }

    /// 渲染和引擎耗时。
    pub fn render_other_ms(&self) -> f64 {
        self.render_other_ms.value()
    }

    /// 上一帧结束到本帧开始的时间。
    pub fn render_gap_ms(&self) -> f64 {
        self.render_gap_ms.value()
    }
}

/// 记录平滑后的毫秒耗时。
#[derive(Clone, Copy, Default)]
struct SmoothedMs(Option<f64>);

impl SmoothedMs {
    /// 把计时器采样换算为毫秒。
    fn sample(&mut self, duration: Duration) {
        self.sample_ms(duration.as_secs_f64() * 1000.0);
    }

    /// 首帧直接取样，随后做指数平滑。
    fn sample_ms(&mut self, ms: f64) {
        self.0 = Some(self.0.map_or(ms, |previous| previous * 0.86 + ms * 0.14));
    }

    /// 未采到第一帧前沿用零值，避免把零计入平滑。
    fn value(self) -> f64 {
        self.0.unwrap_or_default()
    }
}

impl PerfStats {
    /// 将上个计时点以来的耗时记入指定阶段。
    fn advance(&mut self, scope: PerfScope) {
        let now = Instant::now();
        self.scopes[scope as usize].sample(now.saturating_duration_since(self.mark));
        self.mark = now;
    }

    /// 读取单个调度阶段的耗时。
    pub fn scope_ms(&self, scope: PerfScope) -> f64 {
        self.scopes[scope as usize].value()
    }

    /// 复用调用者的文本缓冲区，调试叠层无需再分配中间字符串。
    pub(super) fn write_scope_section(&self, section: &mut String) {
        for (i, &scope) in PerfScope::ORDER.iter().enumerate() {
            if i > 0 {
                section.push('\n');
            }
            let _ = write!(
                section,
                "  {:>22}: {:>8.2} us",
                scope.label(),
                self.scope_ms(scope) * 1000.0
            );
        }
    }
}

/// 在帧开始时采样整体耗时并重置计时点。
pub fn begin_perf_frame(mut perf: ResMut<PerfStats>) {
    let now = Instant::now();
    let frame_started = perf.frame_started;
    perf.frame_ms
        .sample(now.saturating_duration_since(frame_started));
    if let Some(last_main_finished) = perf.last_main_finished {
        perf.render_gap_ms
            .sample(now.saturating_duration_since(last_main_finished));
    }
    perf.frame_started = now;
    perf.mark = now;
}

/// 在帧结束时汇总主线程与剩余耗时。
pub fn finish_perf_frame(mut perf: ResMut<PerfStats>) {
    let main_ms = Instant::now()
        .saturating_duration_since(perf.frame_started)
        .as_secs_f64()
        * 1000.0;
    let measured_main_ms: f64 = perf.scopes.iter().map(|sample| sample.value()).sum();
    perf.main_ms.sample_ms(main_ms);
    perf.main_other_ms
        .sample_ms((main_ms - measured_main_ms).max(0.0));
    let frame_ms = perf.frame_ms();
    perf.render_other_ms
        .sample_ms((frame_ms - main_ms).max(0.0));
    perf.last_main_finished = Some(Instant::now());
}

/// 注册性能观测点，业务系统之间的顺序由游戏调度插件维护。
pub struct PerfPlugin;

impl Plugin for PerfPlugin {
    /// 以帧开始与结束系统包围各个采样点。
    fn build(&self, app: &mut App) {
        app.add_plugins(bevy::diagnostic::FrameTimeDiagnosticsPlugin::default())
            .init_resource::<PerfStats>()
            .add_systems(First, begin_perf_frame)
            .add_systems(Last, finish_perf_frame);
        register_markers(app);
    }
}
