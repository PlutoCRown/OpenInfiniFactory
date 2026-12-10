//! 字符串 id 目录骨架：Vec + HashMap，以及全局 RwLock 读写辅助

use std::collections::{HashMap, HashSet};

use std::sync::{LazyLock, Mutex};

/// 条目提供跨存档的标识和错误信息所用的类别名。
pub trait CatalogEntry {
    const LABEL: &'static str;
    fn string_id(&self) -> &str;
}

/// 通用字符串 id 目录
#[derive(Clone, Debug)]
pub struct StringIdCatalog<Id, Def> {
    defs: Vec<Def>,
    by_string: HashMap<String, Id>,
}

impl<Id, Def> Default for StringIdCatalog<Id, Def> {
    fn default() -> Self {
        Self {
            defs: Vec::new(),
            by_string: HashMap::new(),
        }
    }
}

impl<Id, Def> StringIdCatalog<Id, Def>
where
    Id: Copy + From<u16> + Into<u16>,
    Def: CatalogEntry,
{
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }

    pub fn get(&self, id: Id) -> Option<&Def> {
        self.defs.get(Into::<u16>::into(id) as usize)
    }

    pub fn id_by_string(&self, string_id: &str) -> Option<Id> {
        self.by_string.get(string_id).copied()
    }

    pub fn string_id(&self, id: Id) -> Option<&str> {
        self.get(id).map(|d| d.string_id())
    }

    pub fn iter(&self) -> impl Iterator<Item = (Id, &Def)> {
        self.defs
            .iter()
            .enumerate()
            .map(|(i, def)| (Id::from(i as u16), def))
    }

    /// 注册条目；`string_id` 重复或目录满则返回 Err
    pub fn register(&mut self, def: Def) -> Result<Id, String> {
        let sid = def.string_id();
        if self.by_string.contains_key(sid) {
            return Err(format!("duplicate {} id '{sid}'", Def::LABEL));
        }
        if self.defs.len() >= u16::MAX as usize {
            return Err(format!("{} catalog full", Def::LABEL));
        }
        let id = Id::from(self.defs.len() as u16);
        self.by_string.insert(sid.to_string(), id);
        self.defs.push(def);
        Ok(id)
    }
}

/// 注册后需要跨关卡借用的本地化键，按字符串去重复用。
static STATIC_KEYS: LazyLock<Mutex<HashSet<&'static str>>> = LazyLock::new(Mutex::default);

/// 为资源包的本地化键提供稳定引用，重新读取同一关卡时复用旧键。
pub fn leak_str(s: &str) -> &'static str {
    let mut keys = STATIC_KEYS.lock().expect("catalog string lock");
    if let Some(&key) = keys.get(s) {
        return key;
    }
    let key = Box::leak(s.to_owned().into_boxed_str());
    keys.insert(key);
    key
}

/// 为资源目录生成强类型句柄、全局锁与统一读写入口。
macro_rules! define_global_catalog {
    ($key:ident, $name:ident, $label:literal, $mode:ident $(|$seed:ident|)? { $($field:ident: $ty:ty = $value:expr),* $(,)? }) => {
        paste::paste! {
            /// 本地化键和稳定标识通用于四类资源，其余属性按目录声明。
            #[derive(Clone, Debug)]
            pub struct [<$name Def>] {
                pub string_id: String,
                pub name_key: &'static str,
                pub short_name_key: &'static str,
                pub description_key: &'static str,
                $(pub $field: $ty,)*
            }

            /// 资源包内的短句柄，存档仍使用字符串标识。
            #[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize)]
            pub struct [<$name Id>](pub u16);

            impl From<u16> for [<$name Id>] {
                /// 从目录索引构造句柄。
                fn from(v: u16) -> Self { Self(v) }
            }
            impl From<[<$name Id>]> for u16 {
                /// 还原目录索引。
                fn from(id: [<$name Id>]) -> u16 { id.0 }
            }
            impl super::catalog_store::CatalogEntry for [<$name Def>] {
                const LABEL: &'static str = $label;
                /// 返回跨会话稳定的资源标识。
                fn string_id(&self) -> &str { &self.string_id }
            }
            /// 此类资源的运行时目录。
            pub type [<$name Catalog>] = super::catalog_store::StringIdCatalog<[<$name Id>], [<$name Def>]>;

            /// 全局目录，安装新资源包时整体替换。
            static CATALOG: std::sync::LazyLock<std::sync::RwLock<[<$name Catalog>]>> =
                std::sync::LazyLock::new(Default::default);

            /// 在读锁内查询，确保首次查询可使用兜底资源。
            fn read<R>(query: impl FnOnce(&[<$name Catalog>]) -> R) -> R {
                [<ensure_fallback_ $key _catalog>]();
                query(&CATALOG.read().expect("catalog lock"))
            }

            /// 取得目录快照。
            pub fn [<$key _catalog>]() -> [<$name Catalog>] { read(Clone::clone) }

            /// 安装完整资源包，初始化规则按目录类型区分。
            pub fn [<install_ $key _catalog>](catalog: [<$name Catalog>]) {
                *CATALOG.write().expect("catalog lock") = prepare(catalog);
            }

            /// 根据句柄读取定义，未知句柄沿用各目录的兜底策略。
            pub fn [<$key _def>](id: [<$name Id>]) -> [<$name Def>] {
                read(|c| c.get(id).unwrap_or_else(|| missing(c, id)).clone())
            }

            /// 精确查询只持有读锁，不复制整份目录或替换未知标识。
            pub fn [<$key _id_by_string>](key: &str) -> Option<[<$name Id>]> {
                read(|c| c.id_by_string(key))
            }

            define_global_catalog!(@$mode $key, [<$name Catalog>], [<$name Def>], [<$name Id>],
                [<ensure_fallback_ $key _catalog>], [<fallback_ $key _id>],
                [<resolve_ $key _id>], [<FALLBACK_ $key:upper _STRING_ID>] $(, $seed)?, { $($field: $value),* });
        }
    };
    (@fallback $key:ident, $catalog:ident, $def:ident, $id:ident, $ensure:ident,
        $fallback:ident, $resolve:ident, $sid:ident, { $($field:ident: $value:expr),* }) => {
        /// 资源包缺失时使用的占位块标识。
        pub const $sid: &str = "fallback";
        impl $catalog {
            /// 未命中的字符串使用兜底块。
            pub fn resolve_id(&self, key: &str) -> $id {
                self.id_by_string(key).unwrap_or_else(|| self.fallback_id())
            }
            /// 尚未安装的非空目录也可退回首个条目。
            pub fn fallback_id(&self) -> $id {
                self.id_by_string($sid).or_else(|| (!self.is_empty()).then_some($id(0)))
                    .expect("catalog must contain fallback")
            }
        }
        /// 补齐占位块后再安装。
        fn prepare(mut catalog: $catalog) -> $catalog {
            ensure_entry(&mut catalog);
            catalog
        }
        /// 安装和并发首次访问都在写锁内复查，避免重复注册。
        fn ensure_entry(catalog: &mut $catalog) {
            if catalog.id_by_string($sid).is_none() {
                catalog.register($def {
                    string_id: $sid.to_owned(),
                    name_key: "block.fallback",
                    short_name_key: "short.fallback",
                    description_key: "desc.fallback",
                    $($field: $value,)*
                }).expect("unique fallback block");
            }
        }
        /// 在首次读取时补齐占位块。
        pub fn $ensure() {
            if CATALOG.read().expect("catalog lock").id_by_string($sid).is_none() {
                ensure_entry(&mut CATALOG.write().expect("catalog lock"));
            }
        }
        /// 返回当前占位块句柄。
        pub fn $fallback() -> $id { read($catalog::fallback_id) }
        /// 将字符串解析为有效句柄。
        pub fn $resolve(key: &str) -> $id { read(|c| c.resolve_id(key)) }
        /// 未知句柄使用占位块的定义。
        fn missing(c: &$catalog, _: $id) -> &$def { c.get(c.fallback_id()).expect("fallback def") }
    };
    (@strict $key:ident, $catalog:ident, $def:ident, $id:ident, $ensure:ident,
        $fallback:ident, $resolve:ident, $sid:ident, $seed:ident, { $($field:ident: $value:expr),* }) => {
        /// 安装真实目录时保持条目和顺序不变。
        fn prepare(catalog: $catalog) -> $catalog { catalog }
        /// 未安装资源包时首次查询提供四种基础颜色。
        pub fn $ensure() {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| {
                let mut catalog = CATALOG.write().expect("catalog lock");
                if catalog.is_empty() {
                    for (key, $seed) in super::FALLBACK_STAMP_SEED_COLORS {
                        use super::catalog_store::leak_str;
                        let name = format!("{}.{key}", stringify!($key));
                        catalog.register($def {
                            string_id: key.to_owned(),
                            name_key: leak_str(&name),
                            short_name_key: leak_str(&format!("short.{name}")),
                            description_key: leak_str(&format!("desc.{name}")),
                            $($field: $value,)*
                        }).expect("unique seed color");
                    }
                }
            });
        }
        /// 已解析的颜色句柄必须属于已安装的目录。
        fn missing(_: &$catalog, id: $id) -> &$def {
            panic!(concat!("unknown ", stringify!($id), " {}"), id.0)
        }
    };
}
