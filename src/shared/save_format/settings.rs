use super::{Cursor, Encoder, SaveFormatError as Error, write_string};
use bevy::prelude::IVec3;
use oif_sim::Facing;
use oif_sim::blocks::{
    BlockKind, FALLBACK_MATERIAL_STRING_ID, MaterialBlockId, PaintMaterialId, StampMaterialId,
    fallback_material_id, material_catalog, paint_catalog, paint_id_by_string, resolve_material_id,
    stamp_catalog, stamp_id_by_string,
};
use oif_sim::world::grid::{
    BlockSettings, ConverterMode, ConverterSettings, GeneratorMode, GeneratorSettings,
    GoalSettings, RollerSettings, SignDisplay, SignSettings, StamperSettings, TeleportSettings,
};

/// 一个设置字段的双向编码，旧数字资源表只用于读取。
pub(super) trait Field: Sized {
    /// 按当前版本写入字段。
    fn write(&self, out: &mut Encoder);
    /// 按存档的资源标识模式读取字段。
    fn read(cursor: &mut Cursor<'_>, strings: bool) -> Result<Self, Error>;
}

/// 字段顺序即二进制布局，读写两端从同一份声明展开。
macro_rules! settings {
    ($($kind:ident { $($field:ident),+ }),+ $(,)?) => { paste::paste! {
        /// 只写入与方块种类匹配的配置。
        pub(super) fn write_settings(out: &mut Encoder, kind: BlockKind, settings: &BlockSettings) {
            match (kind, settings) {
                $((BlockKind::$kind, BlockSettings::$kind(s)) => { $(s.$field.write(out);)+ })+
                _ => {}
            }
        }

        /// 按所属方块读取配置，拒绝无配置的种类。
        pub fn read_settings(cursor: &mut Cursor<'_>, kind: BlockKind, strings: bool) -> Result<BlockSettings, Error> {
            Ok(match kind {
                $(BlockKind::$kind => BlockSettings::$kind([<$kind Settings>] {
                    $($field: Field::read(cursor, strings)?,)+
                }),)+
                _ => return Err(Error::InvalidSettings),
            })
        }
    }};
}

settings! {
    Generator { mode, material, facing },
    Goal { material, facing, stamps, paints },
    Stamper { stamp },
    Roller { paint },
    Converter { mode, input, output },
    Teleport { name, pair },
    Sign { text, display },
}

/// 定义标量及枚举的双向编码，参数名由调用端提供。
macro_rules! field {
    ($ty:ty, |$value:ident, $out:ident| $write:expr, |$cursor:ident, $strings:ident| $read:expr) => {
        impl Field for $ty {
            /// 写入该类型的固定布局。
            fn write(&self, $out: &mut Encoder) {
                let $value = self;
                $write
            }
            /// 读取该类型并校验标签。
            fn read($cursor: &mut Cursor<'_>, $strings: bool) -> Result<Self, Error> {
                $read
            }
        }
    };
}

/// 简单枚举的编号同时决定读写两端，朝向需要携带出错编号。
macro_rules! tags {
    ($ty:ident, $error:expr, $($variant:ident = $tag:literal),+) => {
        field!($ty, |v, out| out.bytes.push(match v { $(Self::$variant => $tag),+ }),
            |c, _ids| match c.read_u8()? {
                $($tag => Ok(Self::$variant),)+
                value => Err(($error)(value)),
            }
        );
    };
}
tags!(
    Facing,
    Error::InvalidFacing,
    North = 0,
    East = 1,
    South = 2,
    West = 3
);
tags!(
    ConverterMode,
    |_| Error::InvalidSettings,
    AnyInput = 0,
    SpecificInput = 1
);

field!(
    String,
    |v, out| write_string(&mut out.bytes, v),
    |c, _ids| c.read_string()
);
field!(
    IVec3,
    |v, out| {
        for value in v.to_array() {
            out.bytes.extend(value.to_le_bytes());
        }
    },
    |c, _ids| c.read_pos()
);

field!(
    GeneratorMode,
    |v, out| match v {
        Self::Period { period, offset } => {
            out.bytes.push(0);
            out.bytes.extend(period.to_le_bytes());
            out.bytes.extend(offset.to_le_bytes());
        }
        Self::Link { anchor } => {
            out.bytes.push(1);
            anchor.write(out);
        }
    },
    |c, ids| match c.read_u8()? {
        0 => Ok(Self::Period {
            period: c.read_u64()?,
            offset: c.read_u64()?
        }),
        1 => Ok(Self::Link {
            anchor: Field::read(c, ids)?
        }),
        _ => Err(Error::InvalidSettings),
    }
);

/// 这些可选字段使用独立的存在标记，材料槽沿用原来的字符串布局。
trait TaggedField: Field {}
// 传送配对和生成器连接坐标。
impl TaggedField for IVec3 {}
// 告示牌文字。
impl TaggedField for String {}
// 验收器印花槽。
impl TaggedField for StampMaterialId {}
// 验收器漆面槽。
impl TaggedField for PaintMaterialId {}

/// 空材料写成空标识，旧存档显式记录的兜底材料也视为未选择。
impl Field for Option<MaterialBlockId> {
    /// 不增加标记字节，保持旧存档的朝向等后续字段位置不变。
    fn write(&self, out: &mut Encoder) {
        match self {
            Some(id) => id.write(out),
            None => write_string(&mut out.bytes, ""),
        }
    }

    /// 旧数字编号仍按原规则消耗一个字节。
    fn read(c: &mut Cursor<'_>, ids: bool) -> Result<Self, Error> {
        if !ids {
            c.read_u8()?;
            return Ok(None);
        }
        let name = c.read_str()?;
        Ok((!name.is_empty() && name != FALLBACK_MATERIAL_STRING_ID)
            .then(|| resolve_material_id(name)))
    }
}

impl<T: TaggedField> Field for Option<T> {
    /// 可选字段只在存在时追加负载。
    fn write(&self, out: &mut Encoder) {
        out.bytes.push(self.is_some() as u8);
        if let Some(value) = self {
            value.write(out);
        }
    }

    /// 旧版标记只有 1 表示存在。
    fn read(c: &mut Cursor<'_>, ids: bool) -> Result<Self, Error> {
        (c.read_u8()? == 1).then(|| T::read(c, ids)).transpose()
    }
}

impl<T: TaggedField + Copy, const N: usize> Field for [Option<T>; N] {
    /// 按面顺序保存槽位。
    fn write(&self, out: &mut Encoder) {
        for slot in self {
            slot.write(out);
        }
    }

    /// 固定数量的槽位不写入额外长度。
    fn read(c: &mut Cursor<'_>, ids: bool) -> Result<Self, Error> {
        let mut slots = [None; N];
        for slot in &mut slots {
            *slot = Field::read(c, ids)?;
        }
        Ok(slots)
    }
}

// 告示牌的展示物用单字节区分空、材料和印花，无额外存在标记。
field!(
    Option<SignDisplay>,
    |v, out| match v {
        Some(SignDisplay::Material(id)) => {
            out.bytes.push(1);
            id.write(out);
        }
        Some(SignDisplay::Stamp(id)) => {
            out.bytes.push(2);
            id.write(out);
        }
        None => out.bytes.push(0),
    },
    |c, ids| match c.read_u8()? {
        0 => Ok(None),
        1 => Ok(Some(SignDisplay::Material(Field::read(c, ids)?))),
        2 => Ok(Some(SignDisplay::Stamp(Field::read(c, ids)?))),
        _ => Err(Error::InvalidSettings),
    }
);

field!(
    MaterialBlockId,
    |v, out| {
        let names = out.material.get_or_init(material_catalog);
        write_string(
            &mut out.bytes,
            names.string_id(*v).unwrap_or(FALLBACK_MATERIAL_STRING_ID),
        );
    },
    |c, ids| {
        if ids {
            Ok(resolve_material_id(c.read_str()?))
        } else {
            c.read_u8()?;
            Ok(fallback_material_id())
        }
    }
);

/// 印花和油漆共享旧四色编号，字符串模式仍保留各自的错误类型。
macro_rules! color_id {
    ($name:ident) => {
        paste::paste! {
            field!(
                [<$name MaterialId>],
                |v, out| {
                    let names = out.[<$name:lower>].get_or_init([<$name:lower _catalog>]);
                    let key = names.string_id(*v).unwrap_or_else(|| {
                        panic!("unknown {}MaterialId {}", stringify!($name), v.0)
                    });
                    write_string(&mut out.bytes, key);
                },
                |c, ids| {
                    if ids {
                        let id = c.read_str()?;
                        return [<$name:lower _id_by_string>](id)
                            .ok_or_else(|| Error::[<Unknown $name MaterialId>](id.to_owned()));
                    }
                    let color = ["red", "green", "blue", "yellow"]
                        .get(c.read_u8()? as usize)
                        .ok_or(Error::InvalidSettings)?;
                    [<$name:lower _id_by_string>](color).ok_or(Error::InvalidSettings)
                }
            );
        }
    };
}

color_id!(Stamp);
color_id!(Paint);
