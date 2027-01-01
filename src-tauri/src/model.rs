#![cfg_attr(test, allow(warnings))] // 整个文件在测试时禁用该警告

use crate::api_model;
use crate::support::util::{
    CONNECTION_CONNECT_TIMEOUT, CONNECTION_NORMAL_TIMEOUT, vec8_to_display_string,
};
use redis::{ProtocolVersion, RedisWrite, ToRedisArgs, ToSingleRedisArg};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashMap;
use std::time::Duration;

/// 终端输出格式，对应 redis-cli `--raw` / `--csv` / `--json`；默认 TTY
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, Type, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CliOutputMode {
    #[default]
    Standard,
    Raw,
    Json,
    Csv,
}

/// 前后端 IPC 字节格式：utf8 文本或 base64 原始字节（hex/binary/msgpack 等视图格式在前端处理）
#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum BytesFormat {
    #[default]
    UTF8, // 默认字符串（UTF-8 lossy）
    Base64, // 原始字节的 Base64 编码
}

/// 连接 meta 值（与前端 JSON 结构一致，供 specta 导出）
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(untagged)]
pub enum ConnMetaValue {
    String(String),
    Number(f64),
    Bool(bool),
    Object(HashMap<String, ConnMetaValue>),
    Array(Vec<ConnMetaValue>),
    Null,
}

// 连接信息
api_model!(
    #[derive(Default)]
    ConnConfig {
        id: String,
        name: String,

        host: String,
        port: u16,
        // 传输：缺省 tcp。unix 时用 socket_path；未开 SSH 为本机套接字，开了 SSH 则由跳板在远端打开
        #[serde(default)]
        network: String,
        #[serde(default)]
        socket_path: String,
        username: String,
        password: String,
        db: u16,

        // 集群模式
        cluster: bool,

        // SSL连接
        ssl: bool,
        ssl_option: SslOption,

        // 哨兵模式
        sentinel: bool,
        sentinel_option: SentinelOption,

        // SSH隧道
        ssh: bool,
        ssh_option: SshOption,

        // 网络代理。与 SSH 同时开启时只用来连跳板；缺省视为未开，不影响旧连接
        #[serde(default)]
        proxy: bool,
        #[serde(default)]
        proxy_option: ProxyOption,

        // 扩展元信息（分组、命令映射、库别名等，与前端 conn.meta 一致）
        #[serde(default)]
        meta: HashMap<String, ConnMetaValue>,
    }
);

impl ConnConfig {
    /// 从 meta.commandMap 解析命令映射（键为小写原命令名）。
    pub fn command_map(&self) -> HashMap<String, String> {
        let mut map = HashMap::new();
        let Some(ConnMetaValue::Object(obj)) = self.meta.get("commandMap") else {
            return map;
        };
        for (k, v) in obj {
            let ConnMetaValue::String(mapped) = v else {
                continue;
            };
            let cmd = k.trim().to_ascii_lowercase();
            let mapped = mapped.trim();
            if !cmd.is_empty() && !mapped.is_empty() {
                map.insert(cmd, mapped.to_string());
            }
        }
        map
    }

    /// 通信协议（meta.protocol）：仅 resp3 生效，其余/缺省均为默认 RESP2
    pub fn protocol_version(&self) -> ProtocolVersion {
        match self.meta.get("protocol") {
            Some(ConnMetaValue::String(p)) if p.eq_ignore_ascii_case("resp3") => {
                ProtocolVersion::RESP3
            }
            _ => ProtocolVersion::RESP2,
        }
    }

    /// meta.protocol 是否为 resp3
    pub fn is_resp3(&self) -> bool {
        self.protocol_version().supports_resp3()
    }

    /// 仅 `network=unix` 走套接字。空串和其它值都当 TCP，兼容旧连接。
    pub fn is_unix(&self) -> bool {
        self.network.eq_ignore_ascii_case("unix")
    }

    /// 极简模式（meta.uiMode=minimal）：仅键值与终端；连接时跳过 CLIENT SETNAME
    pub fn is_minimal_mode(&self) -> bool {
        matches!(
            self.meta.get("uiMode"),
            Some(ConnMetaValue::String(s)) if s == "minimal"
        )
    }
}

fn default_ssl_insecure() -> bool {
    true
}

api_model!(SslOption {
    key: String,
    cert: String,
    ca: String,
    /// 跳过服务端证书与主机名校验。缺省 true：旧连接没这个字段时，仍是原先「勾了 SSL 就 #insecure」。
    #[serde(default = "default_ssl_insecure")]
    insecure: bool,
    /// TLS 握手报给服务端的名字。空串用连接主机。
    #[serde(default)]
    sni: String,
});

impl Default for SslOption {
    fn default() -> Self {
        Self {
            key: String::new(),
            cert: String::new(),
            ca: String::new(),
            insecure: true,
            sni: String::new(),
        }
    }
}

api_model!(
    #[derive(Default)]
    SentinelOption {
        master_name: String,
        master_username: String,
        master_password: String,
    }
);

api_model!(
    /// 信息页哨兵拓扑。只含这条连接监视的那一个 master。
    SentinelTopology {
        master_name: String,
        /// 本次查询连上的哨兵，取连接配置里的 host:port。`SENTINEL sentinels` 不含自己。
        self_addr: String,
        /// 该 master 的 quorum；哨兵没报则为 0
        quorum: u64,
        master: SentinelPeer,
        replicas: Vec<SentinelPeer>,
        /// 其他哨兵，已去掉和 self_addr 相同的地址
        sentinels: Vec<SentinelPeer>,
    }
);

api_model!(
    /// 哨兵眼里的一个节点。flags 为哨兵原文，如 `master`、`slave,s_down`。
    SentinelPeer {
        addr: String,
        flags: String,
        /// 副本的 master-link-down-time，毫秒。主库和哨兵为 0
        link_down_ms: u64,
    }
);

api_model!(
    #[derive(Default)]
    SshOption {
        host: String,
        port: u16,

        login_type: String, // pwd 密码, pkfile 私钥文件, agent 本机 SSH Agent
        username: String,
        password: String,
        pkfile: String,
        passphrase: String,
    }
);

// 连接级网络代理。proxy=false 时忽略。
// proxy_mode: system | manual；proxy_type: http | https | socks5 | socks5h
api_model!(ProxyOption {
    proxy_mode: String,
    proxy_type: String,
    host: String,
    port: u16,
    username: String,
    password: String,
});

impl Default for ProxyOption {
    /// 手动代理的占位：本机 7897 的 HTTP 代理，模式仍是 system。
    fn default() -> Self {
        Self {
            proxy_mode: "system".into(),
            proxy_type: "http".into(),
            host: "127.0.0.1".into(),
            port: 7897,
            username: String::new(),
            password: String::new(),
        }
    }
}

// 前端勾选「使用系统代理」时的只读检测结果（不含密码）
api_model!(
    #[derive(Default)]
    SystemProxyDetect {
        /// 是否将走代理
        found: bool,
        /// none / env / windows / macos
        source: String,
        proxy_type: String,
        host: String,
        port: u16,
        has_auth: bool,
    }
);

/// serde 缺字段时用的建连超时秒数。
fn default_connection_timeout_secs() -> u64 {
    CONNECTION_CONNECT_TIMEOUT.as_secs()
}

// 全局应用设置：由前端 settings 同步，新连接/重连时快照 connection_timeout / command_timeout
api_model!(AppSettings {
    #[serde(default = "default_connection_timeout_secs")]
    connection_timeout_secs: u64,
    command_timeout_secs: u64,
});

impl Default for AppSettings {
    /// 建连 10 秒、命令 30 秒。和常量默认值一致。
    fn default() -> Self {
        Self {
            connection_timeout_secs: CONNECTION_CONNECT_TIMEOUT.as_secs(),
            command_timeout_secs: CONNECTION_NORMAL_TIMEOUT.as_secs(),
        }
    }
}

impl AppSettings {
    /// 超时夹到 5–300 秒，避免 0 或特别大的值把连接挂死。
    pub fn normalized(self) -> Self {
        Self {
            connection_timeout_secs: self.connection_timeout_secs.clamp(5, 300),
            command_timeout_secs: self.command_timeout_secs.clamp(5, 300),
        }
    }

    /// 建连超时。
    pub fn connection_timeout(&self) -> Duration {
        Duration::from_secs(self.connection_timeout_secs)
    }

    /// 单次命令的读写超时。
    pub fn command_timeout(&self) -> Duration {
        Duration::from_secs(self.command_timeout_secs)
    }
}

// 数据库信息
api_model!(RedisDB { db: u16, size: u64 });

// 信息 图形
api_model!(
    #[derive(Default)]
    RedisChart {
        node: String,

        // db0:keys=1558,expires=0,avg_ttl=0,subexpiry=0; db1:keys=50,expires=0,avg_ttl=0,subexpiry=0
        key_total: u64,                 // 键总数
        connected_clients: u64,         // 客户端数量
        instantaneous_ops_per_sec: f64, // 命令执行数/秒
        used_memory: u64,               // 内存使用量
        instantaneous_input_kbps: f64,  // 网络输入
        instantaneous_output_kbps: f64, // 网络输出

        total_connections_received: u64, // 服务器接受的总连接数
        total_commands_processed: u64,   // 服务器处理的总命令数

        // 计算缓存命中率: Cache Hit Ratio = keyspace_hits / (keyspace_hits + keyspace_misses)
        keyspace_hits: u64,   // 在主字典中成功查找键的数量
        keyspace_misses: u64, // 在主字典中查找键失败的数量
        cache_hit_ratio: f64, // 缓存命中率
    }
);

// 信息 info命令
api_model!(RedisInfo {
    node: String,
    info: String,
});

// 集群节点
api_model!(
#[derive(Default)]
RedisNode {
    id: String,
    node: String,
    flags: String,
    slots: Option<String>,
    slave_of_node: Option<String>
});

// 扫描参数
api_model!(ScanParam {
    #[serde(rename = "match")]
    pattern: String,

    #[serde(rename = "type")]
    scan_type: Option<String>,

    cursor: Option<ScanCursor>,

    /// 完全匹配：true 时后端 EXISTS；false 时 SCAN
    exact: bool,

    /// Redis SCAN COUNT（来自前端 keyScanCount）；0 时后端兜底
    count: u64,
});

// fieldScan 按类型的扩展参数：Stream 范围、STRING 大值预览阈值等
api_model!(FieldScanMeta {
    /// Stream XREVRANGE 上界和下界
    max_id: String,
    min_id: String,
    /// STRING 全量加载字节上限；超过且未 force 时仅 GETRANGE 预览前 value_preview_bytes
    value_byte_limit: Option<u64>,
    value_preview_bytes: Option<u64>,
    force_full_value: Option<bool>,
    /// List LRANGE / Array ARSCAN 下界；空则 0
    list_min_index: Option<i64>,
    /// List LRANGE 上界（空则 len-1）；Array ARSCAN 上界（空则索引最大值）
    list_max_index: Option<i64>,
    /// List 扫描方向：true 从 max 向 min，false 从 min 向 max
    list_desc: Option<bool>,
    /// Stream 扫描方向：true 从 max 向 min（XREVRANGE），false 从 min 向 max（XRANGE）
    stream_desc: Option<bool>,
    /// VectorSet 浏览模式：true 随机采样（VRANDMEMBER，无分页）；false 范围查询（VRANGE）；默认 true
    vectorset_sample: Option<bool>,
    /// ZSet 分数下界；空/缺省则 -inf。任一侧非空即走 ZRANGEBYSCORE
    #[serde(default)]
    zset_min_score: Option<String>,
    /// ZSet 分数上界；空/缺省则 +inf
    #[serde(default)]
    zset_max_score: Option<String>,
    /// TimeSeries：时间下界；空则 `-`
    #[serde(default)]
    ts_min: Option<String>,
    /// TimeSeries：时间上界；空则 `+`；续页时由 `stream_cursor` 覆盖一端
    #[serde(default)]
    ts_max: Option<String>,
    /// TimeSeries：`FILTER_BY_VALUE` 下界；与 `ts_max_value` 任一非空才加过滤
    #[serde(default)]
    ts_min_value: Option<String>,
    /// TimeSeries：`FILTER_BY_VALUE` 上界
    #[serde(default)]
    ts_max_value: Option<String>,
    /// TimeSeries 扫描方向：true=`TS.REVRANGE`（新→旧），false=`TS.RANGE`；默认 true
    #[serde(default)]
    ts_desc: Option<bool>,
    /// Trie：`FT.SUGGET` 前缀，明文；空或缺省为空前缀
    #[serde(default)]
    trie_prefix: Option<String>,
    /// Trie：是否带 `FUZZY`
    #[serde(default)]
    trie_fuzzy: Option<bool>,
    /// Trie：`MAX`；缺省用 `FieldScanParam.count`
    #[serde(default)]
    trie_max: Option<u64>,
    /// PathHash：`None` 列路径；`Some`（含空串）进入该路径看字段。wire 与 fieldScan 行 key 一致
    #[serde(default)]
    pathhash_path: Option<String>,
});

api_model!(FieldScanParam {
    key: RedisKey,
    count: u64,
    cursor: Option<ScanCursor>,
    /// HSCAN/SSCAN/ZSCAN 的 MATCH pattern（前端字段名 match）
    #[serde(rename = "match")]
    pattern: String,
    /// 完全匹配：true 时走 HGET / SISMEMBER / ZSCORE
    exact: bool,
    meta: Option<FieldScanMeta>,
    bytes_format: Option<BytesFormat>, // 扫描/展示用字节格式
    /// 是否拉取 TYPE/TTL/MEMORY/HLEN；前端续扫时为 false
    include_meta: Option<bool>,
    /// 续扫时传入（include_meta=false），避免重复 TYPE
    key_type: Option<String>,
    /// Hash 扫描是否附带 HTTL（默认 false 以提速）
    include_field_ttl: Option<bool>,
});

api_model!(XInfoGroup{
    name: String,
    consumers: usize,
    pending: usize,
    last_delivered_id: String,
    entries_read: Option<usize>,
    lag: Option<usize>
});

api_model!(XInfoConsumer {
    name: String,
    pending: usize,
    idle: usize,
});

api_model!(
#[derive(Default)]
FieldScanValue {
    hash: Vec<RedisHashItem>,
    set: Vec<String>,
    zset: Vec<RedisZetItem>,
});

// 扫描游标
api_model!(
#[derive(Default)]
ScanCursor {
    ready_nodes: Vec<String>,
    now_node: String,
    /// SCAN 游标 IPC 用字符串，避免 JS Number 超过 2^53 丢精度导致续扫卡死
    #[serde(with = "u64_as_string")]
    #[specta(type = String)]
    now_cursor: u64,
    /// Stream：entry id；VectorSet VRANGE：上一页末元素 wire；TimeSeries：上一页边缘 timestamp（倒序最小 / 正序最大）
    stream_cursor: String,
    finished: bool,
});

// 扫描结果
api_model!(ScanResult {
    key_list: Vec<RedisKey>,
    cursor: ScanCursor,
});

api_model!(FieldScanResult {
    #[serde(rename = "type")]
    key_type: String,
    ttl: i64,
    size: u64,
    #[specta(type = specta_typescript::Any)]
    value: serde_json::Value,
    cursor: ScanCursor,
    length: usize, // String/Hash字段：原始 bytes 长度；集合类型：元素总数(HLEN/LLEN/SCARD/ZCARD/XLEN/ARCOUNT)
    /// STRING 因超过 value_byte_limit 仅返回预览片段时为 true
    value_truncated: bool,
    /// Array：ARLEN（逻辑长度 maxIndex+1）；其它类型为 None
    #[serde(default, skip_serializing_if = "Option::is_none")]
    logical_length: Option<u64>,
    /// Vector Set：VDIM（向量维度）；其它类型为 None
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vector_dim: Option<u64>,
    /// TopK：`TOPK.INFO` 的 k（最多保留的元素数）；其它类型或读取失败为 None
    #[serde(default, skip_serializing_if = "Option::is_none")]
    topk_k: Option<u64>,
});

// 大值下载：把 STRING 键的原始字节分块写到前端选好的本地路径
api_model!(RedisValueDownload {
    key: RedisKey,
    file: String,
});

// STRING 大值下载进度（后台线程 emit，避免阻塞 Tauri 命令线程导致 macOS UI 不刷新）
api_model!(ValueDownloadEvent {
    id: String,
    percent: u8,
    finished: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
});

// Redis键: 由于键是字节存储的，考虑转换为utf-8字符串显示后可能会丢失信息，因此封装为对象
// 备注: bytes 序列化为 base64。合法 UTF-8 键可省略 bytes（空 Vec），to_bytes 回退 key.as_bytes()；
//       非法 UTF-8 / 二进制键必须带 bytes，key 仅作 lossy 展示。
api_model!(RedisKey {
    key: String,    // 显示

    #[serde(with = "v8_base64")]
    #[specta(type = String)]
    bytes: Vec<u8>, // 修改、删除等依据；UTF-8 可省略（JSON 为 Base64 字符串）
});

impl RedisKey {
    /// 发给 Redis 的原始字节。`bytes` 为空时用 `key` 的 UTF-8。
    pub fn to_bytes(&self) -> &[u8] {
        // 扫描 UTF-8 键 / 手动新增键：bytes 为空，用 key；二进制键：必须用 bytes
        if self.bytes.is_empty() {
            self.key.as_bytes()
        } else {
            &self.bytes
        }
    }

    /// 合法 UTF-8 去掉重复的 `bytes`，二进制键补上 lossy 的显示名。
    pub fn to_normal(&self) -> Self {
        if self.key.is_empty() {
            RedisKey::from(self.bytes.clone())
        } else if self.bytes.is_empty() {
            RedisKey::from(self.key.clone())
        } else {
            self.clone()
        }
    }
}

impl From<&str> for RedisKey {
    /// 文本键只留 `key`，不重复存 `bytes`。
    fn from(s: &str) -> Self {
        // 字符串构造的键本身是 UTF-8，无需再带一份 bytes
        RedisKey {
            key: s.to_string(),
            bytes: Vec::new(),
        }
    }
}
impl From<String> for RedisKey {
    /// 和 `&str` 一样，合法文本不带 `bytes`。
    fn from(s: String) -> Self {
        RedisKey {
            key: s,
            bytes: Vec::new(),
        }
    }
}
impl From<Vec<u8>> for RedisKey {
    /// 能解成 UTF-8 就只留显示名，否则 `key` 用 lossy，`bytes` 留原字节。
    fn from(bytes: Vec<u8>) -> Self {
        // 合法 UTF-8：只留 key，省略 bytes，降低 SCAN 全量时的 IPC/前端内存
        match String::from_utf8(bytes) {
            Ok(key) => RedisKey {
                key,
                bytes: Vec::new(),
            },
            Err(e) => {
                let bytes = e.into_bytes();
                RedisKey {
                    key: vec8_to_display_string(&bytes),
                    bytes,
                }
            }
        }
    }
}

impl From<RedisKey> for String {
    /// 给日志和错误信息用的显示名。没有 `key` 时从字节 lossy 解码。
    fn from(redis_key: RedisKey) -> Self {
        if redis_key.key.is_empty() {
            String::from_utf8_lossy(&redis_key.bytes).to_string()
        } else {
            redis_key.key.clone()
        }
    }
}

impl ToRedisArgs for RedisKey {
    /// 命令参数用原始字节，不用 lossy 的显示名。
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        out.write_arg(self.to_bytes())
    }
}
impl ToSingleRedisArg for RedisKey {}

// 复制键：COPY source destination [DB destination-db] [REPLACE]
api_model!(RedisCopyParam {
    source: RedisKey,
    destination: RedisKey,
    db: u16,
});

// 批量删除
api_model!(RedisBatchKey {
    #[serde(rename = "match")]
    pattern: String,
    key_list: Vec<RedisKey>,
});

// 批量更新过期时间
api_model!(RedisBatchTtl {
    key_list: Vec<RedisKey>,
    ttl: i64
});

/// 导出格式缺省是 csv。
fn default_export_format() -> String {
    "csv".into()
}

// 导出（csv：DUMP 格式；cmd：redis-cli 可执行命令文本）
api_model!(RedisExportCsv {
    #[serde(rename = "match")]
    pattern: String,
    key_list: Vec<RedisKey>,
    file: String,
    with_ttl: bool,
    #[serde(default = "default_export_format")]
    export_format: String,
});

impl From<RedisExportCsv> for RedisBatchKey {
    /// 导出参数里和批量删除共用的 pattern、键列表。
    fn from(value: RedisExportCsv) -> Self {
        RedisBatchKey {
            pattern: value.pattern,
            key_list: value.key_list,
        }
    }
}

// 导入
api_model!(RedisImportCsv {
    file: String,
    ttl: i64,
    handle_ttl: String, // TTL处理: 尝试读取 parse, 自定义 custom, 永久 forever
    handle_conflict: String, // 冲突处理: 覆盖 replace, 忽略 ignore
});

// 跨连接键传输参数。源/目标按配置 id 后台新建专用连接，结束后断开。
api_model!(RedisMigrateParam {
    task_id: String,
    source_conn_id: String,
    target_conn_id: String,
    source_db: u16,
    target_db: u16,
    /// 与导出一致；有 key_list 时可不依赖
    #[serde(rename = "match")]
    pattern: String,
    key_list: Vec<RedisKey>,
    /// restore | command
    mode: String,
    /// skip | replace
    handle_conflict: String,
    /// continue | stop
    on_error: String,
});

api_model!(RedisMigrateProbe {
    source_conn_id: String,
    target_conn_id: String,
    source_db: u16,
    target_db: u16,
    /// restore | command
    mode: String,
});

api_model!(MigrateProbeResult {
    ok: bool,
    message: String,
});

// Hash条目
api_model!(RedisHashItem{
    key: String,
    value: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    ttl: Option<i64>,
});

// List 条目（fieldScan 返回，index 为 Redis 列表下标）
api_model!(RedisListItem {
    index: i64,
    value: String,
});

// Zset条目
api_model!(RedisZetItem {
    value: String,
    score: f64,
});

// Stream条目
api_model!(RedisStreamItem {
    id: String,
    value: HashMap<String, String>, // map转化为的json字符串
});

// TimeSeries 样本行（fieldScan）；key=timestamp 十进制字符串，value=数值明文（不走 wire/base64）
api_model!(RedisTimeSeriesItem {
    key: String,
    value: String,
});

// TopK 行（fieldScan）：value 为元素 wire，count 为 TOPK.LIST WITHCOUNT 的估算计数
api_model!(RedisTopkItem {
    value: String,
    count: u64,
});

// Trie 行（fieldScan）：value 为词条 wire，score 为本次查询的归一化分数，payload 为 wire（无则为空串）
api_model!(RedisTrieItem {
    value: String,
    score: f64,
    payload: String,
});

// 字段新增
api_model!(RedisFieldAdd {
    /// 目标 Redis 键（与 `RedisFieldSet` / `RedisFieldDel` 一致）；`bytes` 为空时由 `key` 文本 + `key_fmt` 解析
    key: RedisKey,
    mode: String,    // key-新增键, field-新增字段

    #[serde(rename = "type")]
    key_type: String,
    ttl: i64,
    value: String, // 字段类型为String时的值

    list_push_method: String, // lpush, rpush

    /// Array 写入方式：arset（指定索引）/ arinsert（游标插入）
    array_write_method: String,

    /// Vector Set：前端已解析的浮点分量（勿传多格式文本；空=非 vectorset）
    #[serde(default)]
    vector: Vec<f64>,
    /// Vector Set：attrs JSON 文本；空=不设 SETATTR（新建不带属性）
    #[serde(default)]
    attrs: String,

    /// TopK 新建键：`TOPK.RESERVE` 的 k，即最多保留的元素数；其他类型不传
    #[serde(default)]
    topk_k: Option<u64>,

    /// Trie：`FT.SUGADD` 带 `INCR`，已有词条累加分数；缺省覆盖
    #[serde(default)]
    trie_incr: Option<bool>,

    /// Bloom / BloomFltr 新建键：`BF.RESERVE` 错误率，须在 (0, 1)
    #[serde(default)]
    bloom_error_rate: Option<f64>,
    /// Bloom / BloomFltr 新建键：`BF.RESERVE` 容量，须为正整数
    #[serde(default)]
    bloom_capacity: Option<u64>,
    /// Bloom / BloomFltr 新建键：true 时 `BF.RESERVE … NONSCALING`，满了不再扩容
    #[serde(default)]
    bloom_nonscaling: Option<bool>,

    /// Cuckoo 新建键：`CF.RESERVE` 容量，须为正整数
    #[serde(default)]
    cuckoo_capacity: Option<u64>,
    /// Cuckoo 写入：true 时用 `CF.INSERTNX`，已存在的元素跳过
    #[serde(default)]
    cuckoo_nx: Option<bool>,

    /// CMS 新建键：`CMS.INITBYDIM` 的 width，须为正整数
    #[serde(default)]
    cms_width: Option<u64>,
    /// CMS 新建键：`CMS.INITBYDIM` 的 depth，须为正整数
    #[serde(default)]
    cms_depth: Option<u64>,

    /// TDigest 新建键：`TDIGEST.CREATE` 的 compression；空则用服务端默认 100
    #[serde(default)]
    tdigest_compression: Option<u64>,

    /// PathHash：写入路径。空串是合法空路径；缺省当空路径
    #[serde(default)]
    pathhash_path: Option<String>,

    field_value_list: Vec<RedisFieldValue>,

    stream_id: String, // stream

    /// 仅 Redis 顶层键名（`key`）如何解码为字节；不含 Hash/Stream 的字段名
    key_fmt: Option<BytesFormat>,
    /// 除 Redis 键名外的输入：String 值、Hash 字段名与值、List/Set/ZSet 成员、Stream 字段名与值等
    val_fmt: Option<BytesFormat>,

});

// Array ARLASTITEMS（对标 ZSet TopN）
api_model!(RedisArLastItems {
    key: RedisKey,
    /// 返回数量
    count: u64,
    /// true: REV（最近优先）；false: 默认插入顺序中最旧优先
    reverse: bool,
    val_fmt: Option<BytesFormat>,
});

api_model!(RedisArLastItemsItem {
    /// 结果序位（0 起，非 Redis 索引；ARLASTITEMS 不返回槽位）
    index: i64,
    /// None = Redis null（空槽）；Some = 按 val_fmt 编码后的值
    value: Option<String>,
});

// 键的 INFO 元数据一行，如 ARINFO / TOPK.INFO（保序；字段名与 Redis 回复一致）
api_model!(RedisKeyInfoItem {
    field: String,
    value: String,
});

// PathHash：PHPREFIXES / PHPATHCOUNT PREFIX
api_model!(RedisPathHashQuery {
    key: RedisKey,
    /// 查询串或 PREFIX。明文或 wire，由 val_fmt 决定
    query: String,
    val_fmt: Option<BytesFormat>,
});

// 按元素查询（Bloom BF.MEXISTS；Cuckoo CF.MEXISTS + CF.COUNT；CMS CMS.QUERY）
api_model!(RedisFieldQuery {
    key: RedisKey,
    /// 元素 wire，与 fieldScan 行 value 一致。TDigest 的分位和数值走明文
    items: Vec<String>,
    val_fmt: Option<BytesFormat>,
    /// TDigest：`summary` / `quantile` / `cdf`。其他类型忽略
    #[serde(default)]
    kind: Option<String>,
});

// 查询结果一行。Bloom 的 count 恒为 None；Cuckoo 填估算次数；TDigest 填 result 明文
api_model!(RedisFieldQueryItem {
    /// 元素 wire，与入参 items 对应。TDigest summary 用 min / max / p50 等键
    value: String,
    /// Bloom / Cuckoo：可能存在 / 不存在。CMS：计数大于 0
    exists: bool,
    /// 估算计数；Bloom 没有计数时为 None
    count: Option<i64>,
    /// TDigest 的 MIN / MAX / QUANTILE / CDF 明文；空结构为 nan。其他类型为 None
    #[serde(default)]
    result: Option<String>,
});

// Vector Set：按元素读写 attrs（VGETATTR / VSETATTR；不随 VRANGE）
api_model!(RedisVAttr {
    key: RedisKey,
    /// 元素名 wire（与 fieldScan 行 key 一致）
    field_key: String,
    /// 仅 VSETATTR：JSON 文本；空串删除属性
    #[serde(default)]
    attrs: String,
    val_fmt: Option<BytesFormat>,
});

// Vector Set VSIM：相似度查询（WITHSCORES 固定开启）
api_model!(RedisVSim {
    key: RedisKey,
    /// ele | values
    mode: String,
    /// ELE：查询元素名（按 val_fmt 解码）
    #[serde(default)]
    field_key: String,
    /// VALUES：查询向量
    #[serde(default)]
    vector: Vec<f64>,
    /// COUNT；默认由调用方填
    count: u64,
    /// 是否 WITHATTRIBS
    with_attribs: bool,
    /// FILTER 表达式；空=不加
    #[serde(default)]
    filter: String,
    /// EPSILON；None=不加
    epsilon: Option<f64>,
    /// EF；None=不加
    ef: Option<u64>,
    val_fmt: Option<BytesFormat>,
});

api_model!(RedisVSimItem {
    /// 元素名（val_fmt 编码）
    key: String,
    /// 相似度 1=同向，0=反向
    score: f64,
    /// WITHATTRIBS 时返回；无属性为空串
    #[serde(default)]
    attrs: String,
});

// Vector Set 元素（field_scan 返回，含向量+属性）
api_model!(RedisVectorSetItem {
    /// 元素名（val_fmt 编码）
    name: String,
    /// 向量 JSON 数组字符串 "[1.0, 2.0, ...]"
    vector: String,
    /// 属性 JSON 对象字符串 "{\"pos\":\"noun\"}"
    #[serde(default)]
    attrs: String,
});

// 字段修改
api_model!(RedisFieldSet {
    key: RedisKey,
    src_field_value: String,
    field_index: isize,
    field_key: String,
    field_value: String,
    field_score: f64,
    field_ttl: i64, // 字段 TTL（秒），仅 Redis >= 7.4 或 Valkey >= 9.0
    /// true：界面展示/编辑字段 TTL；false：不拉取列表 TTL，保存时仍保留原有过期
    include_field_ttl: Option<bool>,
    /// 编辑字段时解析用户输入（含 Hash 字段名）；Redis 键由 `key` 承载，不再经此格式解析
    val_fmt: Option<BytesFormat>,
    /// Vector Set：前端已解析的浮点分量（与 `RedisFieldAdd.vector` 一致；空=非 vectorset）
    #[serde(default)]
    vector: Vec<f64>,
    /// Vector Set：前端恒提交当前全量 attrs JSON（空串=清除属性，官方约定）
    #[serde(default)]
    attrs: String,
    /// PathHash：字段所在路径。wire 与 fieldScan 一致
    #[serde(default)]
    pathhash_path: Option<String>,
});

// Hash HKEYS / HVALS 共用参数
api_model!(RedisHashKeys {
    key: RedisKey,
    /// Hash 字段名/值解码格式，与 field_get / fieldScan 一致
    val_fmt: Option<BytesFormat>,
});

// List/Set/ZSet 通用弹出：LPOP/RPOP/SPOP/ZPOPMIN/ZPOPMAX
// mode: LPOP/RPOP/SPOP/ZPOPMIN/ZPOPMAX
api_model!(RedisPop {
    key: RedisKey,
    /// 操作模式（LPOP/RPOP/SPOP/ZPOPMIN/ZPOPMAX）
    mode: String,
    /// 弹出元素的展示格式
    val_fmt: Option<BytesFormat>,
});

// 仅更新 Hash 字段过期：HEXPIRE / HPERSIST，不改字段值
api_model!(RedisFieldTtl {
    key: RedisKey,
    field_key: String,
    field_ttl: i64, // >0 秒；-1 永久（HPERSIST）
    /// 字段名编码，与 field_set 的 val_fmt 一致
    val_fmt: Option<BytesFormat>,
});

api_model!(RedisFieldGet {
    key: RedisKey,
    field_index: isize,
    field_key: String,
    /// ZSet 成员定位；Hash 用 field_key、List 用 field_index
    field_value: String,
    /// 为 true 时对 Hash 执行 HTTL；默认 false
    include_field_ttl: Option<bool>,
    val_fmt: Option<BytesFormat>,
    /// PathHash：字段所在路径
    #[serde(default)]
    pathhash_path: Option<String>,
});

// 表格单行 → redis-cli 命令（与 RedisFieldDel 相同的行定位字段）
api_model!(RedisFieldAsCommand {
    key: RedisKey,
    field_index: isize,
    field_key: String,
    field_value: String,
    stream_id: String,
    val_fmt: Option<BytesFormat>,
    /// PathHash：字段或路径所在路径；列路径时 field_key 即路径
    #[serde(default)]
    pathhash_path: Option<String>,
});

// 字段值
api_model!(RedisFieldValue {
    field_key: String,
    field_value: String,
    field_score: f64, // ZSet 分数；TopK / CMS 为本次增量
    field_ttl: i64,   // 字段 TTL（秒），仅 Redis >= 7.4 或 Valkey >= 9.0
    /// VectorSet：VGETATTR 返回的属性 JSON；无属性或其他类型为空串
    #[serde(default)]
    field_attrs: String
});

// ZSet 排名查询
api_model!(RedisZsetRank {
    key: RedisKey,
    member: String,
    val_fmt: Option<BytesFormat>,
});

api_model!(RedisZsetRankResult {
    rank: Option<u64>,
    rev_rank: Option<u64>,
});

// OBJECT 自省：ENCODING / IDLETIME / REFCOUNT / FREQ（*_error 为策略限制等原因）
api_model!(RedisObjectInfo {
    encoding: Option<String>,
    idle_time: Option<u64>,
    /// IDLETIME 因 maxmemory-policy 等不可用时的错误信息
    idle_time_error: Option<String>,
    refcount: Option<u64>,
    freq: Option<u64>,
    /// FREQ 因 maxmemory-policy 等不可用时的错误信息
    freq_error: Option<String>,
});

// ZSet Top/Bottom 范围查询
api_model!(RedisZsetRange {
    key: RedisKey,
    /// true: ZREVRANGE (分数从高到低); false: ZRANGE (分数从低到高)
    reverse: bool,
    /// 返回数量限制
    count: u64,
    /// 值解码格式
    val_fmt: Option<BytesFormat>,
});

api_model!(RedisZsetRangeItem {
    value: String,
    score: f64,
});

// 字段删除
api_model!(RedisFieldDel {
    key: RedisKey,
    field_index: isize,
    field_key: String,
    field_value: String,
    stream_id: String, // stream
    val_fmt: Option<BytesFormat>, // 非 utf8 时 field_key/field_value 为 base64  wire 字符串
    /// PathHash：删字段时的路径；列路径时 field_key 即要删的路径
    #[serde(default)]
    pathhash_path: Option<String>,
    /// PathHash：`PHPATHDEL … WITHSUBPATHS`
    #[serde(default)]
    pathhash_with_subpaths: Option<bool>,
});

// 设置参数
api_model!(RedisSetParam {
    key: RedisKey,
    value: String,
    ttl: i64,
    key_type: Option<String>,
    input_format: Option<BytesFormat>,
});

// 执行命令
api_model!(WorkbenchTable {
    columns: Vec<String>,
    rows: Vec<Vec<String>>,
    /// 可点进值页的列。没有键列时为空。
    key_column: Option<u32>,
    truncated: bool,
});

api_model!(WorkbenchExec {
    text: String,
    table: Option<WorkbenchTable>,
});

api_model!(RedisCommand {
    command: String,
    node: Option<String>,
    auto_broadcast: Option<bool>,
    /// 终端输出格式；`None` 等同 `standard`（TTY）
    output_mode: Option<CliOutputMode>,
});

// 命令执行日志条目
api_model!(CommandLogEntry {
    id: u64,
    timestamp: String,
    db_index: u16,
    command: String,
    args: Vec<String>,
    full_command: String,
    duration_ms: u64,
    error: Option<String>,
});

// 慢日志
api_model!(RedisSlowLog {
    node: String,
    id: u64,
    time: String,
    client: String,
    command: String,
    cost: f64,
    client_name: String
});

// RedisSearch：索引不是键类型。列表来自 FT._LIST + FT.INFO，查询是 FT.SEARCH。
api_model!(SearchKv {
    field: String,
    value: String,
});

api_model!(SearchIndexField {
    identifier: String,
    attribute: String,
    field_type: String,
    /// 仅 TEXT 有。空串表示这项不存在。
    weight: String,
    options: String,
});

api_model!(SearchIndexInfo {
    name: String,
    key_type: String,
    prefixes: String,
    num_docs: String,
    num_records: String,
    num_terms: String,
    fields: Vec<SearchIndexField>,
    /// `FT.INFO` 原文，格式与终端 JSON 输出一致
    raw: String,
});

api_model!(SearchQueryParam {
    index: String,
    query: String,
    offset: u64,
    count: u64,
    with_scores: bool,
    /// 为 true 时带 `NOCONTENT`，只回键名。键树用，避免把向量字段整份拉回来。
    no_content: bool,
    /// 按 FLOAT32 解开的字段名。页面已有 schema，查询时不再为这个打 FT.INFO。
    vector_fields: Vec<String>,
});

api_model!(SearchHit {
    key: String,
    score: Option<String>,
    fields: Vec<SearchKv>,
});

api_model!(SearchQueryResult {
    total: u64,
    hits: Vec<SearchHit>,
});

// 样例导入结果。created 为 false 时同名索引已在，没有写键也没有重建。
api_model!(SearchSampleResult {
    created: bool,
    index: String,
});

// FT.SYNDUMP 按组号收拢。同一组里的词已去重，并按字序排好。
api_model!(SearchSynGroup {
    group: String,
    terms: Vec<String>,
});

// 内存分析：一轮 SCAN + MEMORY USAGE，循环/暂停由前端控制（与键列表 SCAN 同构）
api_model!(RedisMemoryParam {
    #[serde(rename = "match")]
    pattern: Option<String>, // 匹配模式

    size_limit: u64,  // 只收 >= 此字节的键
    scan_count: u64,  // SCAN COUNT
    cursor: Option<ScanCursor>,
    need_key_type: Option<bool>,
});

api_model!(RedisMemoryResult {
    key_list: Vec<RedisKeySize>,
    cursor: ScanCursor,
    /// 本轮 SCAN 拿到的键数（过滤 size_limit 之前，供进度估算）
    scanned: u64,
});

// 内存分析结果
api_model!(RedisKeySize {
    key: String,    // 显示

    #[serde(with = "v8_base64")]
    #[specta(type = String)]
    bytes: Vec<u8>, // 修改、删除等依据（JSON 为 Base64 字符串）

    // 未查 TYPE（如目录内存分析）时为空串，不写成 unknown
    #[serde(rename = "type")]
    key_type: String, // 类型
    size: u64,        // 大小
});

impl From<(Vec<u8>, u64, String)> for RedisKeySize {
    /// 内存分析结果：键按 `RedisKey` 的 UTF-8 规则收，再带上大小和类型。
    fn from((key, size, key_type): (Vec<u8>, u64, String)) -> Self {
        // 与 RedisKey::from 一致：UTF-8 省略 bytes
        let rk = RedisKey::from(key);
        RedisKeySize {
            key: rk.key,
            bytes: rk.bytes,
            size,
            key_type,
        }
    }
}

// 客户端（缺省字段：`parse_client_info` 未写入 JSON 时由结构体 `#[serde(default)]` 填 0 / ""）
api_model!(
    #[serde(default)]
    #[derive(Default)]
    RedisClientInfo {
        id: u64,        // 唯一的 64 位客户端 ID
        addr: String,   // 客户端的地址/端口
        laddr: String,  // 客户端连接到的本地地址/端口（绑定地址）
        fd: u64,        // 对应于套接字的文件描述符
        name: String,   // 客户端使用 CLIENT SETNAME 设置的名称
        age: u64,       // 连接的总持续时间（秒）
        idle: u64,      // 连接的空闲时间（秒）
        flags: String,  // 客户端标志（见下文）
        db: u64,        // 当前数据库 ID
        sub: u64,       // 频道订阅数
        psub: u64,      // 模式匹配订阅数
        ssub: u64,      // 分片频道订阅数。在 Redis 7.0.3 中添加
        multi: i64,     // MULTI/EXEC 上下文中的命令数（无事务时常为 -1）
        watch: u64,     // 此客户端当前正在监视的键数。在 Redis 7.4 中添加
        qbuf: u64,      // 查询缓冲区长度（0 表示没有待处理的查询）
        qbuf_free: u64, // 查询缓冲区的可用空间（0 表示缓冲区已满）
        argv_mem: u64,  // 下一个命令的不完整参数（已从查询缓冲区中提取）
        multi_mem: u64, // 缓冲的多命令使用的内存。在 Redis 7.0 中添加
        obl: u64,       // 输出缓冲区长度
        oll: u64,       // 输出列表长度（当缓冲区满时，回复在此列表中排队）
        omem: u64,      // 输出缓冲区内存使用情况
        tot_mem: u64,   // 此客户端在其各种缓冲区中消耗的总内存
        events: String, // 文件描述符事件（见下文）
        cmd: String,    // 执行的最后一条命令
        user: String,   // 客户端的已认证用户名
        redir: u64,     // 当前客户端跟踪重定向的客户端 id
        resp: u8,       // 客户端 RESP 协议版本。在 Redis 7.0 中添加
        rbp: u64,       // 客户端连接以来其读取缓冲区的峰值大小。在 Redis 7.0 中添加
        rbs: u64,       // 客户端读取缓冲区当前大小（字节）。在 Redis 7.0 中添加
        io_thread: u64, // 分配给客户端的 I/O 线程 ID。在 Redis 8.0 中添加
        raw: String,    // CLIENT LIST 原始行，供前端复制
    }
);

api_model!(SubscribeEvent {
    id: String,
    datetime: String,
    channel: String,
    message: String,
});

api_model!(MonitorEvent {
    id: String,
    datetime: String,
    command: String,
});

api_model!(
    /// 键空间通知事件：后端把 `__keyspace@`/`__keyevent@` 频道解析成 DB/键/事件后推给前端
    NotifyEvent {
        id: String,       // 连接 id，前端按此过滤
        datetime: String, // 与 SubscribeEvent 同格式
        node: String,     // 集群节点地址；单机为空串
        db: u16,          // 解析自频道
        key: String,      // 解析后的键（display string）
        event: String,    // 事件名，如 del / set / expired
    }
);

api_model!(
    /// 通知订阅参数：一次只订一族视角，避免 K+E 同开时同一事件重复成两行
    NotifySubscribeParam {
        perspective: String,     // keyevent | keyspace
        db: Option<u16>,         // None = 所有库（@*）
        pattern: Option<String>, // None/空 = 匹配全部（*）；否则作为频道 glob 模式（keyspace 匹配键名，keyevent 匹配事件名）
    }
);

api_model!(CommandLogEvent {
    id: String,
    entry: CommandLogEntry,
});

api_model!(ExportImportEvent {
    id: String,
    ok_count: u64,
    err_count: u64,
    total_count: u64,
    ignore_count: u64,
    finished: bool
});

// 键传输进度（字段对齐 ExportImportEvent，id 为 task_id）
api_model!(MigrateEvent {
    id: String,
    ok_count: u64,
    err_count: u64,
    total_count: u64,
    ignore_count: u64,
    finished: bool,
    #[serde(default)]
    current_key: String,
    /// 本条是一次失败时的键名；任务级失败或非失败进度为空
    #[serde(default)]
    error_key: String,
    /// 本条是一次失败时的原因（AppError JSON 或 Redis 原文）；否则为空
    #[serde(default)]
    error_message: String,
});

// ACL 用户详情（由 ACL GETUSER 结构化转换而来）
api_model!(
    #[derive(Default)]
    AclUserDetail {
        username: String,
        enabled: bool,
        nopass: bool,
        flags: Vec<String>,
        password_hashes: Vec<String>,
        command_rules: Vec<String>,
        key_patterns: Vec<String>,
        channel_patterns: Vec<String>,
        selectors: Vec<String>
    }
);

// ACL SETUSER 参数（新建/更新用户）
api_model!(AclSetuserParam {
    username: String,
    enabled: bool,
    password_hashes: Vec<String>,
    command_rules: Vec<String>,
    key_patterns: Vec<String>,
    channel_patterns: Vec<String>,
    /// Redis 7.2+ selector，每条为 SETUSER 括号内规则串（如 `-@all +set ~key2`）
    selectors: Vec<String>,
});

// ACL LOG 条目结构（字段顺序与 Redis ACL LOG 文档一致）
api_model!(
    #[derive(Default)]
    AclLogEntry {
        count: u64,
        reason: String,
        context: String,
        object: String,
        username: String,
        age_seconds: f64,
        client_info: String,
        entry_id: u64,
        timestamp_created: u64,
        timestamp_last_updated: u64,
    }
);

/// u64 ↔ 十进制字符串（SCAN 游标会超过 JS 安全整数）
mod u64_as_string {
    use serde::{Deserialize, Deserializer, Serializer};

    /// 游标写成十进制字符串，避免前端把大整数弄丢精度。
    pub fn serialize<S: Serializer>(v: &u64, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&v.to_string())
    }

    /// 从十进制字符串读回 `u64`。
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
        String::deserialize(d)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

//~~~~~ 自定义Vec<u8>序列化为Base64字符串
mod v8_base64 {
    use base64::Engine;
    use base64::prelude::BASE64_STANDARD;
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    /// 字节数组写成标准 Base64 字符串。
    pub fn serialize<S>(bytes: &Vec<u8>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let base64_string = BASE64_STANDARD.encode(bytes);
        serializer.serialize_str(&base64_string)
    }

    /// 从标准 Base64 解回字节。
    pub fn deserialize<'de, D>(deserializer: D) -> Result<Vec<u8>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let base64_string = String::deserialize(deserializer)?;
        let bytes = BASE64_STANDARD
            .decode(base64_string.as_bytes())
            .map_err(|e| Error::custom(format!("Base64 decode error: {}", e)))?;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 只有 uiMode=minimal 才算极简，缺省和 normal 都不是。
    #[test]
    fn is_minimal_mode_reads_ui_mode() {
        let mut conf = ConnConfig::default();
        assert!(!conf.is_minimal_mode());
        conf.meta
            .insert("uiMode".into(), ConnMetaValue::String("minimal".into()));
        assert!(conf.is_minimal_mode());
        conf.meta
            .insert("uiMode".into(), ConnMetaValue::String("normal".into()));
        assert!(!conf.is_minimal_mode());
    }

    /// 命令映射的键转成小写；空名字、空目标和非字符串值丢掉。
    #[test]
    fn command_map_lowercases_and_skips_blank() {
        let mut conf = ConnConfig::default();
        assert!(conf.command_map().is_empty());
        conf.meta.insert(
            "commandMap".into(),
            ConnMetaValue::Object(HashMap::from([
                (" Get ".into(), ConnMetaValue::String("get2".into())),
                (String::new(), ConnMetaValue::String("x".into())),
                ("set".into(), ConnMetaValue::String("  ".into())),
                ("ttl".into(), ConnMetaValue::Number(1.0)),
            ])),
        );
        let map = conf.command_map();
        assert_eq!(map.get("get").map(String::as_str), Some("get2"));
        assert_eq!(map.len(), 1);
    }

    /// 只有 meta.protocol=resp3 才升到 RESP3，大小写不敏感，别的值仍是 RESP2。
    #[test]
    fn protocol_only_resp3_changes_version() {
        let mut conf = ConnConfig::default();
        assert!(!conf.is_resp3());
        assert_eq!(conf.protocol_version(), ProtocolVersion::RESP2);
        conf.meta
            .insert("protocol".into(), ConnMetaValue::String("RESP3".into()));
        assert!(conf.is_resp3());
        assert_eq!(conf.protocol_version(), ProtocolVersion::RESP3);
        conf.meta
            .insert("protocol".into(), ConnMetaValue::String("resp2".into()));
        assert!(!conf.is_resp3());
    }

    /// 未查 TYPE 时 type 是空串；有类型时照常带上。空串不写成 unknown。
    #[test]
    fn redis_key_size_empty_type_is_blank() {
        let bare = RedisKeySize {
            key: "k".into(),
            bytes: vec![],
            key_type: String::new(),
            size: 1,
        };
        let with_type = RedisKeySize {
            key: "k".into(),
            bytes: vec![],
            key_type: "string".into(),
            size: 1,
        };
        let bare_json = serde_json::to_value(&bare).unwrap();
        let typed_json = serde_json::to_value(&with_type).unwrap();
        assert_eq!(bare_json.get("type").and_then(|v| v.as_str()), Some(""));
        assert_eq!(
            typed_json.get("type").and_then(|v| v.as_str()),
            Some("string")
        );
        let back: RedisKeySize = serde_json::from_value(bare_json).unwrap();
        assert!(back.key_type.is_empty());
    }
}
