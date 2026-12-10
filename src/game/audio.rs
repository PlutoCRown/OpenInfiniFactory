use crate::shared::config::GameConfig;
use bevy::audio::{
    AudioPlayer, AudioSink, AudioSinkPlayback, AudioSource, PlaybackSettings, SpatialAudioSink,
    Volume,
};
use bevy::prelude::*;
use std::collections::HashSet;

use crate::game::blocks::BlockKind;
use crate::game::player::controller::FlyCamera;
use crate::game::state::SimulationState;
use crate::game::world::grid::{WorldBlocks, grid_to_world};

/// 空间音效的最大可听距离。
const MAX_SOUND_DISTANCE: f32 = 24.0;
/// 交互反馈（放置/删除/按钮等）相对音效音量的倍率；2D 直达耳朵后比空间音更响，压到约 1/3。
const UI_FEEDBACK_GAIN: f32 = 1.0 / 3.0;
/// 同时播放的机器底噪上限（取距玩家最近的若干个）。
const MAX_MACHINE_AUDIO_LOOPS: usize = 10;

/// 游戏音频事件：只描述声音类型和世界位置，不直接操作音频实体。
#[derive(Message, Clone, Copy)]
pub struct PlaySound {
    pub sound: SoundId,
    pub position: Option<Vec3>,
    pub gain: f32,
    /// 相对收到事件的延迟秒数；用于与回合内动画阶段对齐。
    pub delay: f32,
    /// 播放速度；周期型动作音效据此贴合动画时长。
    pub speed: f32,
}

/// 根据音效名生成资源表，避免加载和查询使用不同的文件名。
macro_rules! sound_assets {
    ($($sound:ident),+ $(,)?) => {
        /// 游戏内可播放的基础音效分类。
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum SoundId { $($sound),+ }

        /// 在同一张表里保留每个音效的强句柄。
        #[derive(Resource)]
        struct SoundAssets {
            music: Handle<AudioSource>,
            effects: Box<[Handle<AudioSource>]>,
        }

        impl FromWorld for SoundAssets {
            /// 按枚举顺序加载同名音效。
            fn from_world(world: &mut World) -> Self {
                let server = world.resource::<AssetServer>();
                paste::paste! {
                    Self {
                        music: server.load("audio/music.wav"),
                        effects: Box::new([$(server.load(concat!("audio/", stringify!([<$sound:snake>]), ".wav"))),+]),
                    }
                }
            }
        }
    }
}

sound_assets! {
    UiClick, BlockPlace, BlockBreak, SelectionTick, MachineWork, MachineMotor, Weld,
    PusherExtend, PusherRetract, DrillBreak, SciFi, Acceptance,
}

impl SoundAssets {
    /// 以枚举下标复用已加载的资源。
    fn source(&self, sound: SoundId) -> Handle<AudioSource> {
        self.effects[sound as usize].clone()
    }
}

/// 音乐播放实体，音量变化时直接更新 sink。
#[derive(Component)]
struct MusicAudio;

/// 模拟期间持续播放的机器底噪实体。
#[derive(Component)]
struct MachineAudioLoop {
    pos: IVec3,
}

/// 注册音频消息、资源和空间音频系统。
pub struct GameAudioPlugin;

impl Plugin for GameAudioPlugin {
    /// 按模拟阶段的提交顺序更新音效。
    fn build(&self, app: &mut App) {
        app.add_message::<PlaySound>()
            .init_resource::<SoundAssets>()
            .add_systems(
                Startup,
                start_music.in_set(crate::game::schedule::GameStartupSet::Presentation),
            )
            .add_systems(
                Update,
                (
                    play_sound_events.after(crate::sim_bridge::present_simulation_turns),
                    sync_machine_audio_loops,
                    update_music_volume,
                    update_machine_audio_volumes,
                )
                    .chain()
                    .in_set(crate::game::schedule::GameSet::Animation),
            );
    }
}

/// 启动全局循环音乐。
fn start_music(mut commands: Commands, assets: Res<SoundAssets>, settings: Res<GameConfig>) {
    commands.spawn((
        MusicAudio,
        AudioPlayer::new(assets.music.clone()),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(
            settings.master_volume * settings.music_volume,
        )),
    ));
}

/// 把音频事件转换成一次性播放实体；交互反馈类不走空间衰减。
fn play_sound_events(
    time: Res<Time>,
    mut commands: Commands,
    mut events: MessageReader<PlaySound>,
    assets: Res<SoundAssets>,
    settings: Res<GameConfig>,
    listener: Query<&GlobalTransform, With<FlyCamera>>,
    mut scheduled: Local<Vec<(PlaySound, f32)>>,
) {
    let listener_position = listener.single().ok().map(GlobalTransform::translation);
    scheduled.extend(events.read().map(|event| (*event, event.delay.max(0.0))));
    let mut index = 0;
    while index < scheduled.len() {
        scheduled[index].1 -= time.delta_secs();
        if scheduled[index].1 > 0.0 {
            index += 1;
            continue;
        }
        let (event, _) = scheduled.swap_remove(index);
        let ui_feedback = matches!(
            event.sound,
            SoundId::UiClick | SoundId::BlockPlace | SoundId::BlockBreak | SoundId::SelectionTick
        );
        let position = event.position.filter(|_| !ui_feedback);
        let gain = if ui_feedback {
            UI_FEEDBACK_GAIN
        } else {
            listener_position
                .zip(position)
                .map_or(1.0, |(listener, source)| {
                    distance_gain(listener.distance(source))
                })
        };
        let volume = settings.master_volume * settings.sfx_volume * event.gain * gain;
        let mut source = commands.spawn((
            AudioPlayer::new(assets.source(event.sound)),
            PlaybackSettings::DESPAWN
                .with_spatial(position.is_some())
                .with_speed(event.speed.max(0.01))
                .with_volume(Volume::Linear(volume)),
        ));
        if let Some(position) = position {
            source.insert(Transform::from_translation(position));
        }
    }
}

/// 让传送带和钻头只在模拟运行且通电时拥有持续底噪，且只保留距玩家最近的若干个。
fn sync_machine_audio_loops(
    mut commands: Commands,
    assets: Res<SoundAssets>,
    settings: Res<GameConfig>,
    simulation: Res<SimulationState>,
    presentation: Res<crate::sim_bridge::SimulationPresentationState>,
    world: Res<WorldBlocks>,
    listener: Query<&GlobalTransform, With<FlyCamera>>,
    loops: Query<(Entity, &MachineAudioLoop)>,
) {
    let listener_position = listener.single().ok().map(GlobalTransform::translation);
    let mut ranked: Vec<(f32, IVec3)> = if simulation.running {
        world
            .blocks()
            .iter()
            .filter_map(|(&pos, block)| {
                let motor = matches!(
                    block.kind,
                    BlockKind::Conveyor | BlockKind::ReverseConveyor | BlockKind::Drill
                );
                (motor && presentation.last_powered_devices.contains(&pos)).then_some(pos)
            })
            .map(|pos| {
                let world_pos = grid_to_world(pos);
                let distance = listener_position
                    .map(|listener| listener.distance(world_pos))
                    .unwrap_or(0.0);
                (distance, pos)
            })
            .filter(|(distance, _)| *distance <= MAX_SOUND_DISTANCE)
            .collect()
    } else {
        Vec::new()
    };
    ranked.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut desired: HashSet<_> = ranked
        .into_iter()
        .take(MAX_MACHINE_AUDIO_LOOPS)
        .map(|(_, pos)| pos)
        .collect();

    for (entity, audio_loop) in &loops {
        if !desired.remove(&audio_loop.pos) {
            commands.entity(entity).despawn();
        }
    }

    for pos in desired {
        commands.spawn((
            MachineAudioLoop { pos },
            AudioPlayer::new(assets.source(SoundId::MachineMotor)),
            PlaybackSettings::LOOP
                .with_spatial(true)
                .with_volume(Volume::Linear(settings.master_volume * settings.sfx_volume)),
            Transform::from_translation(grid_to_world(pos)),
        ));
    }
}

/// 实时更新音乐音量，覆盖总音量和音乐分音量设置。
fn update_music_volume(
    settings: Res<GameConfig>,
    mut sinks: Query<(&mut AudioSink, &mut PlaybackSettings), With<MusicAudio>>,
) {
    let volume = Volume::Linear(settings.master_volume * settings.music_volume);
    for (mut sink, mut playback) in &mut sinks {
        if settings.is_changed() || sink.is_added() {
            playback.volume = volume;
            sink.set_volume(volume);
        }
    }
}

/// 实时更新机器底噪的距离衰减与音量设置。
fn update_machine_audio_volumes(
    settings: Res<GameConfig>,
    listener: Query<&GlobalTransform, With<FlyCamera>>,
    mut loops: Query<(&Transform, &mut SpatialAudioSink), With<MachineAudioLoop>>,
) {
    let Ok(listener) = listener.single() else {
        return;
    };
    for (transform, mut sink) in &mut loops {
        sink.set_volume(Volume::Linear(
            settings.master_volume
                * settings.sfx_volume
                * distance_gain(listener.translation().distance(transform.translation)),
        ));
    }
}

/// 把世界距离映射为线性音量，超过最大范围后静音。
fn distance_gain(distance: f32) -> f32 {
    (1.0 - (distance / MAX_SOUND_DISTANCE).clamp(0.0, 1.0)).powi(2)
}
