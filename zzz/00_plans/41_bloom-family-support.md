# 41. Bloom 家族类型支持

> **实现状态**：未开始，后续再做  
> **关联 backlog**：[`docs/zh/changelog/future.md`](../../docs/zh/changelog/future.md)「Bloom 家族：至少能识别类型、打开 INFO/成员，避免点开就报错」  
> **对标**：键详情先对齐 Array / TimeSeries 的 INFO 弹框；查询与写入后置。不要照搬 Hash/Set 的字段扫描  
> **造数**：[`zzz/02_seed/seed_types.py`](../02_seed/seed_types.py) 的 `RedisME:type:bf` / `cf` / `cms` / `topk` / `tdigest`  
> **关键代码（预期）**：`convert.rs`、`util.rs`、`key_scan.rs`、`field_scan.rs`、`info.rs`、`api.rs`；`redis-display.ts`、`RedisValue/*`、`FieldAdd.vue`、`helpers.ts`、`locales/cmd/index.ts` 的 `commandFlags`

> 目标：五种概率结构能在键列表里认出类型，点开详情不再报「未知的值类型」，并能看 INFO。Bloom / Cuckoo / CMS / TDigest **列不出全部成员**；只有 TopK 能 `TOPK.LIST`。查询、写入、新建键、迁移按阶段往后放。

---

## 一、现状

打开 `RedisME:type:bf` 等键时：

- `TYPE` 落到 `ValueType::Unknown(...)`，[`field_scan.rs`](../../src-tauri/src/client/ops/field_scan.rs) 走 `handle_other_value_type` → `KeyTypeUnknown`
- [`KEY_TYPE_LIST`](../../src/utils/redis/redis-display.ts) 没有这五种；`meKeyShort` 显示 `?`
- 类型筛选、新建键下拉都没有入口
- 命令帮助已有 `BF.*` / `CF.*` / `CMS.*` / `TOPK.*` / `TDIGEST.*`（group：`bf` / `cf` / `cms` / `topk` / `tdigest`）
- [`commandFlags`](../../src/locales/cmd/index.ts) 里这些模块命令仍可能缺失；缺 flags 时只读终端会拒绝执行（`AGENTS.md` 已知取舍）

`future.md` 写的「打开 INFO/成员」要按类型拆开：TopK 才有成员列表，其余四种只能 INFO + 按元素查询。

---

## 二、类型语义

Redis 8 起这些结构内置，不必再装 RedisBloom。`TYPE` 名以模块 `RedisModule_CreateDataType` 为准：

| 界面建议名 | `TYPE`      | 能列出内容 | 打开后主要看什么                      | 常用只读命令                           | 常用写入                   |
| ---------- | ----------- | ---------- | ------------------------------------- | -------------------------------------- | -------------------------- |
| Bloom      | `MBbloom--` | 不能       | `BF.INFO`                             | `BF.EXISTS` / `BF.MEXISTS` / `BF.CARD` | `BF.ADD` / `BF.MADD`       |
| Cuckoo     | `MBbloomCF` | 不能       | `CF.INFO`                             | `CF.EXISTS` / `CF.COUNT`               | `CF.ADD` / `CF.DEL`        |
| CMS        | `CMSk-TYPE` | 不能       | `CMS.INFO`（width / depth / count）   | `CMS.QUERY`                            | `CMS.INCRBY`               |
| TopK       | `TopK-TYPE` | 能         | `TOPK.INFO` + `TOPK.LIST … WITHCOUNT` | `TOPK.QUERY` / `TOPK.COUNT`            | `TOPK.ADD` / `TOPK.INCRBY` |
| TDigest    | `TDIS-TYPE` | 不能       | `TDIGEST.INFO`                        | `TDIGEST.MIN/MAX` / `QUANTILE` / `CDF` | `TDIGEST.ADD`              |

INFO 回复与 `ARINFO` / `TS.INFO` 同类：RESP2 扁平键值对，RESP3 Map。可复用 [`parse_info_kv_items`](../../src-tauri/src/client/ops/info.rs)。

redis-rs 没有这五种正式 `ValueType`，一律按 `Unknown("MBbloom--")` 等处理。判断集中到辅助函数（仿 [`is_array_type`](../../src-tauri/src/support/convert.rs)），不要在各 `match` 里散落字符串。`TYPE` 大小写以实现时实测为准，比较用 ignore ascii case。

`SCAN TYPE` 要传原始模块名，不能传界面名。JSON / TimeSeries 已有先例：`json` → `ReJSON-RL`，`timeseries` → `TSDB-TYPE`。

---

## 三、建议决策（实施前可再钉）

| 项           | 建议                                                                                                                                   |
| ------------ | -------------------------------------------------------------------------------------------------------------------------------------- |
| 分阶段       | 41.1 识别 + INFO → 41.2 查询 / TopK 列表 / 简单写入 → 41.3 新建键参数、迁移、导出、flags                                               |
| 能力探测     | **不做**。模块未装时走现有命令错误，与 Array / VectorSet / TimeSeries 一致                                                             |
| 五种都进列表 | 五种都进 `KEY_TYPE_LIST`，筛选才能按 `SCAN TYPE` 分开扫。不要合成一个 Bloom 大类                                                       |
| Tag 简称     | 建议 `B` Bloom、`F` Cuckoo、`M` CMS、`K` TopK、`D` TDigest。避开已占用的 `S/H/L/A/E/Z/V/X/J/T`。实施时再对一下筛选按钮宽度             |
| 展示名       | 英文驼峰，与现有 `TimeSeries` / `VectorSet` 一致：`Bloom` / `Cuckoo` / `CMS` / `TopK` / `TDigest`                                      |
| 颜色         | 五种同色即可，建议 `info` 或 `warning`，不要五种各一色                                                                                 |
| 详情形态     | 41.1：不当表格扫成员。详情区展示 INFO 键值，或默认打开 INFO 弹框。TopK 的列表放到 41.2                                                 |
| IPC 类型名   | 后端 `ui_key_type` 转成小写界面名：`bloom` / `cuckoo` / `cms` / `topk` / `tdigest`。前端 `toKeyTypeLabel` / `toRedisTypeName` 双向对齐 |
| 编码         | 元素名按现有 Hash field 的 wire；INFO 数值明文                                                                                         |
| 复制键       | 继续走 Redis `COPY`，41.1 不必做结构化读写                                                                                             |
| CSV 导出     | 现有逐键 `DUMP`，模块类型多半已能导出；41.1 先手测，不通再补                                                                           |

---

## 四、阶段划分

### 41.1 识别类型，点开看 INFO

对应 future 那条最小可用。验收：种子五键列表有简称，点开不报未知类型，能看到 INFO。

后端：

- `util.rs` 增加五种 `ME_*` / `REDIS_*` 类型名常量
- `ui_key_type_str`：`MBbloom--` → `bloom` 等
- `to_key_type` 反向
- `is_bloom_family_type`（或五个 `is_*_type`）集中判断
- `key_scan.rs` 的 `SCAN TYPE` 把界面名换成原始 `TYPE`
- `field_scan.rs`：这五种不要再 `KeyTypeUnknown`。41.1 可不返回成员，`value` 空、`finished=true`，长度用 INFO 里的 items / count（没有就空）
- `info.rs`：按类型发 `BF.INFO` / `CF.INFO` / `CMS.INFO` / `TOPK.INFO` / `TDIGEST.INFO`，解析复用 `parse_info_kv_items`
- `api.rs` / `me_client.rs` / `macros.rs` 增加 info 命令；改完跑 `vp run typecheck:vue` 所依赖的 specta 生成流程（按仓库现有习惯更新 `tauri-specta.ts`）

前端：

- `KEY_TYPE_LIST`、`toKeyTypeLabel`、`toRedisTypeName`、`redis-display.test.ts`
- `helpers.ts`：`KEY_TYPE_TO_GROUP` 对上 `bf` / `cf` / `cms` / `topk` / `tdigest`；`supportsTableView` 41.1 不要把 Bloom 等当成 Hash 表
- `RedisValue/index.vue`：类型 Tag、INFO 入口（工具栏「更多」对齐 `ARINFO` / `TS.INFO`）
- `TableInfo.vue`：kind 扩到五种 INFO，标题用原命令名
- `KeyMain.vue` 筛选下拉随 `KEY_TYPE_LIST` 自动带上
- i18n：类型展示名。命令文档 group 文案已有

测试：`convert.rs` 类型映射、`key_scan.rs` 的 TYPE 参数、`redis-display.test.ts`。`vp check`、`vp test`、`cargo test --lib --manifest-path src-tauri/Cargo.toml`。

### 41.2 查询与简单写入

按类型做，不要做成同一张「字段表」。

| 类型    | 41.2 建议                                                                |
| ------- | ------------------------------------------------------------------------ |
| Bloom   | 输入元素 → `BF.EXISTS`；可写时 `BF.ADD`                                  |
| Cuckoo  | `CF.EXISTS` / `CF.COUNT`；可写时 `CF.ADD`，删除 `CF.DEL`                 |
| CMS     | 输入元素 → `CMS.QUERY`；可写时 `CMS.INCRBY`                              |
| TopK    | 表格：`TOPK.LIST … WITHCOUNT`；可写时 `TOPK.ADD`。这是唯一接近现有表格的 |
| TDigest | 展示 `MIN`/`MAX`；输入分位 → `QUANTILE`；可写时 `TDIGEST.ADD`            |

还要改：`field.rs` 的 add/del 分支、`FieldAdd.vue` 加元素、`index.vue` 工具栏。只读连接隐藏写入。`CF.DEL` 仅 Cuckoo 有，Bloom 不能按元素删。

### 41.3 完整配套（可再拆）

- 新建键：`BF.RESERVE`、`CF.RESERVE`、`CMS.INITBYDIM`、`TOPK.RESERVE`、`TDIGEST.CREATE`。参数多，不要塞进 41.1
- `commandFlags`：补齐上述命令的 readonly / write / module，只读终端才能执行 `BF.INFO` 等
- 命令模式迁移 [`migrate_payload.rs`](../../src-tauri/src/client/ops/migrate_payload.rs)：现在未知类型直接失败。Bloom 列不出成员，优先 `DUMP`/`RESTORE`，不要假装能还原元素列表
- 单键导出成命令 [`cmd.rs`](../../src-tauri/src/client/ops/cmd.rs)：同样会 `KeyTypeUnsupported`。Bloom 家族没有「全量元素 → 命令」；能做的是 `DUMP` 或注明不支持
- `CMS.MERGE` / `TDIGEST.MERGE` / `BF.SCANDUMP` 不做进首版 UI

---

## 五、不要做的

- 对 Bloom / Cuckoo / CMS / TDigest 做 `SCAN` 式成员列表（命令不存在）
- 41.1 就做新建键全参数表单
- 为这五种单独做能力探测开关
- 把五种合成一个 `SCAN TYPE`（服务器按原始 TYPE 过滤，合在一起扫不出来）

---

## 六、手测键

实例需带 Bloom 家族（Redis 8 或已加载 RedisBloom）。种子：

| 键                     | 41.1 看什么            | 41.2 看什么                          |
| ---------------------- | ---------------------- | ------------------------------------ |
| `RedisME:type:bf`      | 类型 Bloom，`BF.INFO`  | `EXISTS alice` 为是，`EXISTS nobody` |
| `RedisME:type:cf`      | 类型 Cuckoo，`CF.INFO` | `EXISTS` / `COUNT`                   |
| `RedisME:type:cms`     | 类型 CMS，`CMS.INFO`   | `QUERY alice` 约为 3                 |
| `RedisME:type:topk`    | 类型 TopK，`TOPK.INFO` | 列表含 alice / bob / 张三            |
| `RedisME:type:tdigest` | 类型 TDigest，INFO     | MIN=1 MAX=9                          |

无模块的实例：点这些类型应落到现有命令错误，列表里本来就不会出现这些键。

---

## 七、工作量（备忘）

- **41.1**：中小。类型映射和 INFO 通路，前后端分支都要扫一遍，但没有成员扫描
- **41.2**：中等。五种交互不同，TopK 表 + Bloom/Cuckoo EXISTS 优先
- **41.3**：偏杂。新建参数、flags、DUMP 迁移，可继续拆

建议实施顺序：41.1 → 41.2 的 TopK 列表与 Bloom/Cuckoo 查询 → CMS / TDigest 查询 → 41.3。
