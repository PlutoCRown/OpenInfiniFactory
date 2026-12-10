mod block_kind;
mod settings;

use super::save::SaveKind;
use bevy::prelude::*;
use oif_sim::Facing;
use oif_sim::blocks::{BlockData, BlockKind, PersistentLayer, save_stores_facing};
use oif_sim::world::grid::{BlockSettings, WorldBlocks};
use settings::Field;

pub use block_kind::{decode_kind, encode_kind};
pub use settings::read_settings;

pub const MAGIC: &[u8; 4] = b"OIF\0";
/// blocks.bin 当前布局：scene + system + factory + wire_face_panels；string_ids 恒开启
pub const VERSION: u16 = 1;

pub const META_FILE: &str = "meta.json";
pub const BLOCKS_FILE: &str = "blocks.bin";
pub const COVER_FILE: &str = "cover.png";
/// 谜题目录下的水平十字天空盒贴图
pub const SKYBOX_FILE: &str = "skybox.png";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveFormatError {
    UnexpectedEof,
    InvalidMagic,
    UnsupportedVersion(u16),
    UnknownBlockKind(u8),
    UnknownStampMaterialId(String),
    UnknownPaintMaterialId(String),
    InvalidSettings,
    InvalidFacing(u8),
}

impl std::fmt::Display for SaveFormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnexpectedEof => write!(f, "unexpected end of save data"),
            Self::InvalidMagic => write!(f, "invalid blocks.bin magic"),
            Self::UnsupportedVersion(version) => {
                write!(f, "unsupported blocks.bin version {version}")
            }
            Self::UnknownBlockKind(id) => write!(f, "unknown block kind id {id}"),
            Self::UnknownStampMaterialId(id) => write!(f, "unknown stamp material id '{id}'"),
            Self::UnknownPaintMaterialId(id) => write!(f, "unknown paint material id '{id}'"),
            Self::InvalidSettings => write!(f, "invalid block settings payload"),
            Self::InvalidFacing(value) => write!(f, "invalid facing value {value}"),
        }
    }
}

impl std::error::Error for SaveFormatError {}

/// blocks.bin 读取游标
pub struct Cursor<'a>(&'a [u8]);

/// 固定宽度整数均按小端序读取，截断输入统一报告 EOF。
macro_rules! read_numbers {
    ($($ty:ident),*) => { paste::paste! {
        $(/// 读取一个小端整数。
        pub fn [<read_ $ty>](&mut self) -> Result<$ty, SaveFormatError> {
            let raw = self.read_bytes(size_of::<$ty>())?;
            Ok($ty::from_le_bytes(raw.try_into().unwrap()))
        })*
    }};
}

impl<'a> Cursor<'a> {
    /// 从切片起点开始解码。
    pub fn new(data: &'a [u8]) -> Self {
        Self(data)
    }

    /// 返回尚未消费的字节。
    pub fn remaining(&self) -> &[u8] {
        self.0
    }

    read_numbers!(u8, u16, u32, u64, i32);

    /// 读取网格坐标或面法向量。
    fn read_pos(&mut self) -> Result<IVec3, SaveFormatError> {
        Ok(IVec3::new(
            self.read_i32()?,
            self.read_i32()?,
            self.read_i32()?,
        ))
    }

    /// 只有完整取得所需字节后才推进游标。
    pub fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], SaveFormatError> {
        let (head, rest) = self
            .0
            .split_at_checked(len)
            .ok_or(SaveFormatError::UnexpectedEof)?;
        self.0 = rest;
        Ok(head)
    }

    /// 字符串资源名只在需要持有或报错时才复制。
    fn read_str(&mut self) -> Result<&'a str, SaveFormatError> {
        let len = self.read_u16()? as usize;
        std::str::from_utf8(self.read_bytes(len)?).map_err(|_| SaveFormatError::InvalidSettings)
    }

    /// 对必须写入运行时配置的文本取得所有权。
    pub fn read_string(&mut self) -> Result<String, SaveFormatError> {
        self.read_str().map(str::to_owned)
    }
}

/// 二进制文件中的方块段，场景段使用资源名，其他段使用数字标签。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Scene,
    System,
    Factory,
}

/// 编解码共用固定段序，未启用的段仍需写入空计数或完整校验。
fn sections(kind: SaveKind) -> [(Section, bool); 3] {
    let puzzle = kind != SaveKind::Solution;
    [
        (Section::Scene, puzzle),
        (Section::System, puzzle),
        (Section::Factory, kind != SaveKind::Puzzle),
    ]
}

/// 单条解码记录，插入世界时分配运行时标识。
type SavedBlock = (IVec3, BlockData, Option<BlockSettings>);

/// 解码时直接构建世界，工厂附件重建后再按坐标挂载面板。
#[derive(Default)]
pub struct SaveBlocksData {
    pub(super) world: WorldBlocks,
    pub(super) panels: Vec<(IVec3, IVec3)>,
}

/// 单次写入共享资源目录快照，避免按场景方块逐个复制目录。
#[derive(Default)]
struct Encoder {
    bytes: Vec<u8>,
    scene: std::cell::OnceCell<oif_sim::blocks::SceneBlockCatalog>,
    material: std::cell::OnceCell<oif_sim::blocks::MaterialBlockCatalog>,
    stamp: std::cell::OnceCell<oif_sim::blocks::StampMaterialCatalog>,
    paint: std::cell::OnceCell<oif_sim::blocks::PaintMaterialCatalog>,
}

impl Encoder {
    /// 段长在写完后回填，无需先收集方块或复制配置。
    fn section<T>(&mut self, items: impl Iterator<Item = T>, mut write: impl FnMut(&mut Self, T)) {
        let offset = self.bytes.len();
        self.bytes.extend(0u32.to_le_bytes());
        let mut count = 0u32;
        for item in items {
            write(self, item);
            count += 1;
        }
        self.bytes[offset..offset + 4].copy_from_slice(&count.to_le_bytes());
    }

    /// 坐标、种类、标志字节、朝向和设置按原有顺序写入。
    fn block(&mut self, pos: IVec3, block: &BlockData, settings: Option<&BlockSettings>) {
        pos.write(self);
        match block.kind {
            BlockKind::Scene(id) => {
                let catalog = self.scene.get_or_init(oif_sim::blocks::scene_catalog);
                let key = catalog
                    .string_id(id)
                    .unwrap_or(oif_sim::blocks::FALLBACK_SCENE_STRING_ID);
                self.bytes.extend((key.len() as u16).to_le_bytes());
                self.bytes.extend(key.as_bytes());
            }
            kind => {
                self.bytes.push(encode_kind(kind));
                match kind {
                    BlockKind::Material(id) => id.write(self),
                    BlockKind::Stamp(id) => {
                        let catalog = self.stamp.get_or_init(oif_sim::blocks::stamp_catalog);
                        write_string(&mut self.bytes, catalog.string_id(id).unwrap_or("unknown"));
                    }
                    _ => {}
                }
            }
        }
        let facing = save_stores_facing(block.kind);
        self.bytes
            .push(facing as u8 | ((settings.is_some() as u8) << 1));
        if facing {
            block.facing.write(self);
        }
        if let Some(settings) = settings {
            settings::write_settings(self, block.kind, settings);
        }
    }
}

/// 按场景、系统、工厂、线面板顺序直接编码世界，保留不适用的空段。
pub(crate) fn encode_blocks(world: &WorldBlocks, kind: SaveKind) -> Vec<u8> {
    use PersistentLayer::{Puzzle, SolutionFactory};
    let mut out = Encoder::default();
    out.bytes.extend(MAGIC);
    out.bytes.extend(VERSION.to_le_bytes());
    for (section, enabled) in sections(kind) {
        let (source, layer) = match section {
            Section::Scene => (world.blocks(), Puzzle),
            Section::System => (world.system_blocks(), Puzzle),
            Section::Factory => (world.blocks(), SolutionFactory),
        };
        let items = enabled
            .then_some(source)
            .into_iter()
            .flatten()
            .filter(|(_, data)| data.kind.persistent_layer() == Some(layer));
        out.section(items, |out, (&pos, data)| {
            let settings = if section == Section::Scene {
                None
            } else {
                world.block_settings().get(&pos)
            };
            out.block(pos, data, settings);
        });
    }
    let mut positions = std::collections::HashMap::new();
    if kind != SaveKind::Puzzle && !world.wire_face_panels().is_empty() {
        positions.extend(world.blocks().iter().map(|(&pos, block)| (block.id, pos)));
    }
    let panels = world
        .wire_face_panels()
        .iter()
        .filter_map(|face| Some((positions.get(&face.block)?, face.normal)));
    out.section(panels, |out, (pos, normal)| {
        pos.write(out);
        normal.write(out);
    });
    out.bytes
}

/// 解析完整存档，保留全部可恢复数据。
pub fn decode_blocks(bytes: &[u8]) -> Result<SaveBlocksData, SaveFormatError> {
    let mut blocks = SaveBlocksData::default();
    parse_blocks(bytes, SaveKind::Free, Some(&mut blocks))?;
    Ok(blocks)
}

/// 只读取元数据时仍校验每一条二进制记录，但不缓存各层方块。
pub(super) fn parse_blocks(
    bytes: &[u8],
    kind: SaveKind,
    mut target: Option<&mut SaveBlocksData>,
) -> Result<(), SaveFormatError> {
    let mut cursor = Cursor::new(bytes);
    if cursor.read_bytes(MAGIC.len())? != MAGIC {
        return Err(SaveFormatError::InvalidMagic);
    }
    let version = cursor.read_u16()?;
    if version != VERSION {
        return Err(SaveFormatError::UnsupportedVersion(version));
    }
    for (section, enabled) in sections(kind) {
        if section == Section::Factory
            && kind != SaveKind::Solution
            && let Some(data) = &mut target
        {
            data.world.resync_acceptor_structures();
        }
        for _ in 0..cursor.read_u32()? {
            let (pos, block, settings) = read_block(&mut cursor, section)?;
            if !enabled
                || (section == Section::Factory
                    && block.kind.persistent_layer() != Some(PersistentLayer::SolutionFactory))
            {
                continue;
            }
            if let Some(data) = &mut target {
                data.world.insert(pos, block);
                if let Some(settings) = settings {
                    data.world.set_block_settings(pos, settings);
                }
            }
        }
    }
    for _ in 0..cursor.read_u32()? {
        let panel = (cursor.read_pos()?, cursor.read_pos()?);
        if kind != SaveKind::Puzzle
            && let Some(data) = &mut target
        {
            data.panels.push(panel);
        }
    }
    if !cursor.remaining().is_empty() {
        return Err(SaveFormatError::UnexpectedEof);
    }
    Ok(())
}

/// 写入字符串的字节长度和内容。
fn write_string(out: &mut Vec<u8>, value: &str) {
    let len = value.len().min(u16::MAX as usize);
    out.extend((len as u16).to_le_bytes());
    out.extend(&value.as_bytes()[..len]);
}

/// 读取场景字符串或普通方块标签，缺省朝向按北方还原。
fn read_block(c: &mut Cursor<'_>, section: Section) -> Result<SavedBlock, SaveFormatError> {
    let pos = c.read_pos()?;
    let kind = if section == Section::Scene {
        BlockKind::scene(c.read_str()?)
    } else {
        match c.read_u8()? {
            block_kind::MATERIAL => BlockKind::Material(Field::read(c, true)?),
            block_kind::STAMP => BlockKind::Stamp(Field::read(c, true)?),
            other => decode_kind(other)?,
        }
    };
    let flags = c.read_u8()?;
    let facing = if flags & 1 != 0 {
        Field::read(c, true)?
    } else {
        Facing::North
    };
    let settings = (section != Section::Scene && flags & 2 != 0)
        .then(|| read_settings(c, kind, true))
        .transpose()?;
    Ok((pos, BlockData::new(kind, facing), settings))
}
