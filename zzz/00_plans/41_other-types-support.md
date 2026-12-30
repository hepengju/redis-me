# 41. 其他类型支持

> **实现状态**：41.1 识别类型已完成（`0b31943e`，颜色与顺序见 `9f5fb3c8`）；41.2 起未开始  
> **关联 backlog**：[`docs/zh/changelog/future.md`](../../docs/zh/changelog/future.md)「Bloom 家族：至少能识别类型、打开 INFO/成员，避免点开就报错」  
> **对标**：INFO 对齐 [`18_array-type-support.md`](./18_array-type-support.md) / [`30_timeseries-support.md`](./30_timeseries-support.md)；Trie 的 `FT.SUG*` 是 [`33_redisearch-support.md`](./33_redisearch-support.md) 当时没做的部分  
> **造数**：[`zzz/02_seed/seed_types.py`](../02_seed/seed_types.py) 的 `seed_bloom` / `seed_trie`  
> **关键代码**：`convert.rs`、`key_scan.rs`、`field_scan.rs`、`field.rs`、`info.rs`、`model.rs`、`api.rs`、`me_client.rs`、`macros.rs`、`lib.rs`；`redis-display.ts`、`RedisValue/*`、`FieldAdd.vue`、`KeyMain.vue`、`locales/cmd/index.ts`

> 目标：给类型表里还没有内容视图的 7 种类型补上详情、查询和写入，并补收 Valkey 9.2 的 PathHash。各类型能读出的内容差别很大，按类型设计界面，不要统一套 Hash/Set 的字段扫描。

---

## 一、范围与类型表

「其他类型」指 [`redis-display.ts`](../../src/utils/redis/redis-display.ts) 的 `KEY_TYPES` 中没写 `view` 的类型，加上命令文档已收录、类型表尚未收录的 PathHash。

类型表共 17 项。前 10 项已有内容视图：String、Hash、List、Set、SortedSet、VectorSet、Array、Stream、Json、TimeSeries，不在本文范围。

| 简称        | 展示名           | IPC 名      | `TYPE` 原文 | redis-rs `ValueType`  | 命令分组     | 来源                           |
| ----------- | ---------------- | ----------- | ----------- | --------------------- | ------------ | ------------------------------ |
| `B`         | Bloom            | `bloom`     | `MBbloom--` | `BloomFilterRedis`    | `bf`         | Redis 8+ 内置，或 RedisBloom   |
| `C`         | Cuckoo           | `cuckoo`    | `MBbloomCF` | `CuckooFilter`        | `cf`         | 同上                           |
| `M`         | CMS              | `cms`       | `CMSk-TYPE` | `CountMin`            | `cms`        | 同上                           |
| `K`         | TopK             | `topk`      | `TopK-TYPE` | `TopK`                | `topk`       | 同上                           |
| `D`         | TDigest          | `tdigest`   | `TDIS-TYPE` | `TDigest`             | `tdigest`    | 同上                           |
| `R`         | Trie             | `trie`      | `trietype0` | `Trie`                | `suggestion` | Redis 8+ 内置，或 RedisSearch  |
| `F`         | BloomFltr        | `bloomfltr` | `bloomfltr` | `BloomFilterValKey`   | `bf`         | Valkey 8+ 加载 valkey-bloom    |
| `P`（建议） | PathHash（建议） | `pathhash`  | `pathhash`  | `Unknown("pathhash")` | `pathhash`   | Valkey 9.2+ 内置，**尚未收录** |
| `?`         | 原样显示         | 原样透传    | 其它模块名  | `Unknown(_)`          | 无           | 未收录的模块类型               |

- 已收录的 7 种颜色都是 `info`，与 Stream / Json / TimeSeries 相同。
- 简称优先取首字母，冲突时取名字里的其它字母。目前空闲的字母是 `G I N O P Q U W Y`。
- redis-rs 1.8.6 的 `ValueType` 具名变体已全部收录。
- 命令文档里的 `since` 是模块版本（如 `BF.ADD` 为 `1.0.0`），不能当作 Redis 版本判断可用性。
- Bitmap、HyperLogLog 的 `TYPE` 是 `string`，Geo 是 `zset`，Search 索引不是键，都不算在这里。

---

## 二、现状

### 已完成（41.1）

后端：

- [`convert.rs`](../../src-tauri/src/support/convert.rs) 的 `ModuleKeyType::ALL` 集中维护 IPC 名与 `TYPE` 原文，查找忽略大小写。`util.rs` 里原有的 `ME_*` / `REDIS_*` 常量已删除。
- `ui_key_type` / `to_key_type` 双向转换；`redis_scan_type_name` 把 IPC 名换成 `SCAN TYPE` 需要的原文，由 `key_scan.rs` 的 `scan_1_cmd` 调用。
- `bloomfltr` 的 IPC 名与原文相同，不进 `ModuleKeyType`，直接透传。
- `is_opaque_value_type` 判定没有内容视图的类型。`field_scan.rs` 对这些类型返回空数组、`finished=true`、`length=0`，TTL 和内存照常返回。

前端：

- `KEY_TYPES` 是唯一目录。`toKeyTypeLabel` 给列表、筛选和内存分析用；`toRedisRawType` 给键值顶栏用，模块类型显示 `TYPE` 原文。
- `hasValueView` 为假时，`index.vue` 显示空面板「该类型暂不展示内容」，并隐藏复制值、美化和底栏编码选择。
- `KEY_TYPE_ADD_LIST` 只含有内容视图的类型，`KeyMain.vue` 和 `FieldAdd.vue` 的新建入口都用它。
- 筛选下拉两列，按目录顺序先左后右。17 种加 ALL 正好左右各 9 项。
- `helpers.ts` 的 `KEY_TYPE_TO_GROUP` 已接好 7 种，详情页「更多」里的命令文档会跳到对应分组。

### 各路径当前表现

| 路径                       | 实现                                                                      | 表现                                                                  |
| -------------------------- | ------------------------------------------------------------------------- | --------------------------------------------------------------------- |
| 删除、改 TTL、收藏         | 通用命令                                                                  | 可用                                                                  |
| 重命名、创建副本           | 单机 `RENAME` / `COPY`，集群跨 slot 用 `DUMP`/`RESTORE`                   | 代码不区分类型                                                        |
| OBJECT 信息                | `OBJECT *`                                                                | 可用，Bloom 实测编码为 `raw`                                          |
| CSV 导出 / 导入            | `exp.rs` / `imp.rs`，`DUMP`/`RESTORE`                                     | 代码不区分类型，待手测                                                |
| 跨连接迁移（RESTORE 模式） | `migrate.rs`                                                              | 代码不区分类型，待手测                                                |
| 跨连接迁移（命令模式）     | [`migrate_payload.rs`](../../src-tauri/src/client/ops/migrate_payload.rs) | `KeyTypeUnsupported`                                                  |
| 复制为命令、导出命令       | [`cmd.rs`](../../src-tauri/src/client/ops/cmd.rs)                         | `KeyTypeUnsupported`，入口仍然显示                                    |
| 字段增删改                 | `field.rs`                                                                | `KeyTypeUnsupported`，报错里是 redis-rs 变体名，如 `BloomFilterRedis` |
| 只读终端                   | [`commandFlags`](../../src/locales/cmd/index.ts)                          | 已补齐 Bloom 家族 49 条，`FT.SUG*`、`PH*` 原本就有                    |

---

## 三、类型语义

Redis 侧的回复格式在 Redis 8.10 上用 RESP2 和 RESP3 实测过（TopK 列表内容除外）；Valkey 侧依据官方文档，实施前需实测。

| 类型      | 能列出内容         | 打开后主要看什么          | 长度来源                                     | 按元素删除                     |
| --------- | ------------------ | ------------------------- | -------------------------------------------- | ------------------------------ |
| Bloom     | 不能               | `BF.INFO`                 | `BF.CARD` 或 INFO `Number of items inserted` | 不能                           |
| BloomFltr | 不能               | `BF.INFO`                 | 同 Bloom                                     | 不能                           |
| Cuckoo    | 不能               | `CF.INFO`                 | INFO `Number of items inserted`              | `CF.DEL`                       |
| CMS       | 不能               | `CMS.INFO`                | INFO `count`（总计数，不是元素个数）         | 不能                           |
| TopK      | 能，最多 k 个      | `TOPK.LIST … WITHCOUNT`   | 列表条数                                     | 不能                           |
| TDigest   | 不能               | `TDIGEST.INFO` + 常用分位 | INFO `Observations`                          | 不能，只有整体 `TDIGEST.RESET` |
| Trie      | 按前缀取前 N 条    | `FT.SUGGET`               | `FT.SUGLEN`                                  | `FT.SUGDEL`                    |
| PathHash  | 能，路径和字段两层 | `PHPATHSCAN` + `PHSCAN`   | `PHPATHCOUNT`                                | `PHDEL` / `PHPATHDEL`          |

### 回复格式

- INFO：RESP2 是扁平键值对，RESP3 是 Map，可直接用 [`info.rs`](../../src-tauri/src/client/ops/info.rs) 的 `parse_info_kv_items`。字段名带空格且大小写不一（`Number of items inserted`、`count`），原样展示，取值时忽略大小写。
- `BF.INFO` 只发不带参数的形式。带单个字段时 Redis 回单元素数组，Valkey 回整数，`parse_info_kv_items` 处理不了。
- 布尔类（`BF.EXISTS` / `BF.MEXISTS` / `CF.EXISTS` / `CF.DEL` / `TOPK.QUERY`）：RESP2 是 `0/1`，RESP3 是布尔。
- 浮点类（`TOPK.INFO` 的 `decay`、`TDIGEST.*`、`FT.SUGGET` 的分数）：RESP2 是字符串，RESP3 是 Double。
- 空 TDigest 的 `MIN` / `MAX` / `QUANTILE` / `CDF` 返回 `nan`，`RANK` 返回 `-2`；`BYRANK` 越界返回 `inf`。`nan` / `inf` 不能直接当 f64 走 JSON，建议用明文字符串传。
- `TOPK.LIST WITHCOUNT` 和 `FT.SUGGET WITHSCORES` 在两种协议下都是扁平数组。

### 各类型要点

**Bloom / BloomFltr**

- 共用 `BF.ADD` / `BF.MADD` / `BF.EXISTS` / `BF.MEXISTS` / `BF.CARD` / `BF.INFO` / `BF.RESERVE` / `BF.INSERT`，可以共用一套界面和后端实现。
- Valkey 的 `BF.INFO` 多出 `Error rate`、`Tightening ratio`、`Max scaled capacity`，后两项在不可扩展的过滤器上不返回。INFO 按实际返回的字段展示，不写死。
- 不可扩展的过滤器 `Expansion rate` 为 nil（Valkey 文档写明，Redis 侧待实测），`redis_value_to_string` 会转成空串，界面显示 `-`。
- Valkey 没有 `BF.SCANDUMP` / `BF.LOADCHUNK`，`BF.LOAD` 只供 AOF 重写使用。两边的 `DUMP` 数据互不通用。
- 命中只表示「可能存在」，未命中才是确定不存在。

**Cuckoo**

- `CF.ADD` 允许重复加入同一元素，`CF.ADDNX` 只在不存在时加入，`CF.COUNT` 返回估算次数。
- `CF.DEL` 每次删一份。官方警告删除从未加入的元素可能损坏过滤器，界面要二次确认。

**CMS**

- `CMS.QUERY` 返回估算计数，只会偏大。
- 必须先用 `CMS.INITBYDIM` / `CMS.INITBYPROB` 创建，`CMS.INCRBY` 不会自动建键。

**TopK**

- 列表按估算计数降序，一次返回全部，不需要分页。
- `TOPK.ADD` / `TOPK.INCRBY` 返回被挤出的元素或 nil，写入后整表刷新。`TOPK.INCRBY` 增量上限 100000。
- `TOPK.COUNT` 自 RedisBloom 2.4 起已废弃，计数只用 `WITHCOUNT`。

**TDigest**

- 只接受数值。`TDIGEST.QUANTILE` 的参数范围是 0～1。
- 旧模块的 `TDIGEST.INFO` 若没有 `Observations`，用 `Merged weight` + `Unmerged weight`。

**Trie**

- 自动补全建议词典，与 Search 索引无关。只有 `FT.SUGADD` / `FT.SUGDEL` / `FT.SUGGET` / `FT.SUGLEN` 四条命令，没有 INFO。valkey-search 没有这组命令。
- `FT.SUGGET` 默认只回 5 条，必须显式带 `MAX`；没有游标。
- 实测空前缀 `""` 能列出词条，`*` 是字面量、查不到，前缀匹配不区分大小写。
- `WITHSCORES` 返回的分数经过归一化（写入 1 的 `alice` 查出来约 0.45），读不回原始分数。
- `FT.SUGADD` 对已有词条默认覆盖分数，带 `INCR` 则累加。`WITHPAYLOADS` 时无 payload 的词条回 nil。

**PathHash**

- 一个键下有多个路径，每个路径是一张字段表。路径、字段、值都是二进制安全的，空路径合法。
- `PHPATHSCAN` 按字节序返回路径，`COUNT` 是每页上限。游标是 `1:6170702f617069` 这样的不透明字符串，放不进 `ScanCursor.now_cursor`（u64），要走 `stream_cursor`。
- `PREFIX` 是字面前缀，不认分隔符（`app` 也匹配 `apple`）。`PHSCAN` 与 `HSCAN` 一样支持 `MATCH` glob。
- `PHPREFIXES` 从长到短返回查询串的祖先路径。
- 删掉最后一个字段会删掉该路径，删掉最后一个路径会删掉整个键。`PHPATHDEL … WITHSUBPATHS` 会连带删除所有同前缀路径。

---

## 四、建议决策

| 项          | 建议                                                                                                                              |
| ----------- | --------------------------------------------------------------------------------------------------------------------------------- |
| 分阶段      | 41.1 识别（已完成）→ 41.2 只读详情 → 41.3 写入 → 41.4 新建键与配套 → 41.5 PathHash                                                |
| 拆开 `view` | 现在 `view` 同时决定有无内容视图和能否新建。41.2 起给 `KEY_TYPES` 加独立的新建标记，`KEY_TYPE_ADD_LIST` 改看它                    |
| 详情形态    | 列不出内容的类型在主区直接显示 INFO 和查询框，不要只留一个弹框入口。TopK / Trie 用表格，TopK 的 INFO 放工具栏「更多」             |
| 数据通路    | 表格类走 `field_scan`；INFO 和查询各走一个按类型分发的 IPC，不为每种类型各加一套命令                                              |
| 类型判断    | 后端直接匹配 `ValueType::BloomFilterRedis` 等变体。Bloom 与 BloomFltr 在 `convert.rs` 加一个合并判断                              |
| 能力探测    | 不新增。已存在的键说明服务端支持该类型；新建入口只按已有的 `isValkey` 区分产品                                                    |
| 编码        | 元素名、词条、路径、字段走现有 wire（Base64）。计数、分数、分位和 INFO 用明文。查询框输入按 `field_scan_0_exact` 的约定当明文处理 |
| 前缀输入    | Trie 和 PathHash 的前缀原样发送，不能经过 `buildScanPattern`，否则会被包成 `*kw*`                                                 |
| 只读连接    | 写入入口跟随 `canEdit`                                                                                                            |
| 未知类型    | 保持空面板和现有键级操作                                                                                                          |

---

## 五、阶段划分

### 41.2 只读详情

验收：7 种类型点开都能看到内容或 INFO，RESP2 / RESP3 结果一致，新建入口不出现。

后端：

- `info.rs` 增加一个按类型分发的 INFO 入口，覆盖 Bloom、BloomFltr、Cuckoo、CMS、TopK、TDigest，复用 `parse_info_kv_items` 和 `RedisArInfoItem`。
- 新增按元素查询入口：`BF.MEXISTS`、`CF.MEXISTS` + `CF.COUNT`、`CMS.QUERY`、`TOPK.QUERY`。统一返回「元素 + 是否命中 + 计数」。
- TDigest 的 `TDIGEST.MIN` / `MAX` / `QUANTILE` / `CDF` 并入同一个查询入口，结果用明文字符串。
- `field_scan_0_get` 增加 TopK、Trie 分支，同时在 `is_opaque_value_type` 里排除它们。只排除不写分支会报不支持。
- TopK 行可复用 `RedisZetItem`；Trie 行要带 payload，在 `model.rs` 新增。Trie 的 `FUZZY` 放进 `FieldScanMeta`。
- `resolve_field_scan_length` 按 §三 补长度。`BF.CARD` 在旧模块上不存在，取 INFO 字段更稳。
- `handle_other_value_type` 的报错改用 `ui_key_type`。
- 新 IPC 依次接 `me_client.rs`、`macros.rs`、`api.rs`、`lib.rs` 的 `tauri_specta_commands`。`tauri-specta.ts` 在 debug 启动时生成。

前端：

- `redis-display.ts` 拆开内容视图与新建标记，给这 7 种打开 `view`。
- `RedisValue/` 下新增一个详情组件，承载 INFO 表、查询框和本次查询记录。查询记录只留在界面上，并注明这不是全部成员。
- `index.vue` 在 `placeholderType` 旁加分支。不处理的话，`applyDefaultViewType` 会把这些类型落到 JSON 编辑器，显示 `[]`。
- `helpers.ts`：`supportsTableView` 只加 `topk` / `trie`。`supportsFieldServerScan`、`shouldFieldScanAuto`、`supportsFieldRowRefresh` 都不加。
- `TableInfo.vue` 增加通用 INFO 种类，标题用原命令名。
- 表格列按 `MeColumn[]` 描述。行菜单里的编辑、删除、复制为命令先隐藏，工具栏的新增按钮也先隐藏。
- 底栏编码选择：有元素名的类型显示，TDigest 隐藏。CMS 的长度是总计数，底栏 `textLength` 的「总数」文案要区分。
- 补 `zh-cn.ts` / `en.ts` 文案。

| 类型              | 41.2 界面                                                                                                      |
| ----------------- | -------------------------------------------------------------------------------------------------------------- |
| Bloom / BloomFltr | INFO + 输入元素查是否存在，结果写「可能存在 / 不存在」                                                         |
| Cuckoo            | INFO + 查是否存在和估算次数                                                                                    |
| CMS               | INFO + 查估算计数                                                                                              |
| TopK              | 元素、估算计数两列表格；INFO 进「更多」                                                                        |
| TDigest           | INFO + MIN / MAX 和 P50 / P90 / P95 / P99；可输入分位或数值查询。空结构显示空状态                              |
| Trie              | 前缀输入框 + 模糊开关，表格列为词条、分数、payload。默认空前缀；结果达到 `MAX` 时提示已截断，可加大 `MAX` 重查 |

测试：`convert.rs`、`info.rs`、回复解析（RESP2 / RESP3、空结构、`nan`）、`redis-display.test.ts`、`helpers.test.ts`。跑 `vp check`、`vp test`、`vp run typecheck:vue`、`cargo test --lib --manifest-path src-tauri/Cargo.toml`。

### 41.3 写入

| 类型              | 写入                                             | 删除                               |
| ----------------- | ------------------------------------------------ | ---------------------------------- |
| Bloom / BloomFltr | `BF.INSERT … NOCREATE ITEMS`                     | 无                                 |
| Cuckoo            | `CF.INSERT … NOCREATE ITEMS`，可选 `CF.INSERTNX` | `CF.DEL`，需确认                   |
| CMS               | `CMS.INCRBY`，界面只收正整数                     | 无                                 |
| TopK              | `TOPK.ADD` / `TOPK.INCRBY`，提示被挤出的元素     | 无                                 |
| TDigest           | `TDIGEST.ADD`，可一次多个数值                    | `TDIGEST.RESET` 放「更多」，需确认 |
| Trie              | `FT.SUGADD`，可选 `INCR`                         | `FT.SUGDEL`                        |

- `field.rs` 的 `field_add0` / `field_del0` 加分支。`field_add0` 在 `mode=field` 时不查键是否存在，所以 Bloom / Cuckoo 用 `NOCREATE`，避免键过期后被悄悄重建成默认参数。
- 批量写入的回复可能在数组里夹带单条错误，要逐项检查。
- Trie 不提供「编辑分数」：读不回原始分数，预填会把分数改错。只提供新增（可覆盖）和累加。
- `FT.SUGDEL` 删掉最后一条后键是否还在，实施时实测，并按结果决定刷新还是关闭详情。
- `FieldAdd.vue` 按类型切换表单。写入后刷新 INFO 和长度。

### 41.4 新建键与配套

新建键只暴露必填参数和少量常用项，其余用服务端默认值。`RedisFieldAdd` 需要增加创建参数。

| 类型              | 创建命令         | 表单参数                 |
| ----------------- | ---------------- | ------------------------ |
| Bloom / BloomFltr | `BF.RESERVE`     | 错误率、容量、是否可扩展 |
| Cuckoo            | `CF.RESERVE`     | 容量                     |
| CMS               | `CMS.INITBYDIM`  | width、depth             |
| TopK              | `TOPK.RESERVE`   | k                        |
| TDigest           | `TDIGEST.CREATE` | compression（可选）      |
| Trie              | `FT.SUGADD`      | 至少一个词条和分数       |

- 新建入口按 `isValkey` 过滤：Valkey 只给 BloomFltr，Redis 不给 BloomFltr。模块缺失时沿用服务端报错。
- 先创建再写入时，后一步失败要清掉刚建的键。

迁移与导出：

- 优先 `DUMP`/`RESTORE`，要求目标端有兼容的模块。手测 CSV 导出导入和 RESTORE 模式迁移。
- 命令模式迁移和整键复制为命令保持不支持，提示改用 RESTORE 模式或 CSV。TopK 缺被挤出的历史，Trie 缺原始分数，重建都会失真。
- 详情页和 `KeyTree.vue` 右键里的「复制为命令」对这些类型隐藏或置灰。
- Bloom / Cuckoo 若确需命令模式，可用 `*.SCANDUMP` / `*.LOADCHUNK`，仅限 Redis 之间。

### 41.5 PathHash

工作量接近一个完整的新类型，可独立排期。

1. 识别：`KEY_TYPES` 加 `PathHash`（简称 `P`，颜色 `info`，内置类型不写 `raw`），`KEY_TYPE_TO_GROUP` 加 `pathhash`。IPC 名与原文相同，不用进 `ModuleKeyType`。筛选变成 19 项，左 10 右 9。
2. 造数：`seed_types.py` 加 `RedisME:type:pathhash`，含空路径、中文、二进制和超过一页的路径；无 `PHSET` 时跳过。
3. 浏览：仿 `is_array_type` 加 `is_pathhash_type`，并在 `is_opaque_value_type` 排除。主区用 `PHPATHSCAN` 分页列路径，选中路径后用 `PHSCAN` 看字段。长度取 `PHPATHCOUNT`。
4. 写入：`PHSET` 新增和修改，`PHDEL` 删除。`PHPATHDEL … WITHSUBPATHS` 先用 `PHPATHCOUNT … PREFIX` 算出影响条数再确认。
5. 配套：`PHPREFIXES` 祖先查询放弹框。内容可完整读出，命令模式迁移和复制为命令用 `PHSET` / `PHMSET` 还原。

---

## 六、不要做的

- 给 Bloom / BloomFltr / Cuckoo / CMS / TDigest 做成员列表。
- 把 Bloom 和 BloomFltr 合成一个筛选项。`SCAN TYPE` 一次只能过滤一种原文。
- 把 Trie 的查询分数当原始分数回写或导出。
- `CMS.MERGE`、`TDIGEST.MERGE`、`*.SCANDUMP` / `*.LOADCHUNK` 和 Valkey 的 `SEED` / `TIGHTENING` 等高级参数进首版界面。
- 为每种类型单独加能力探测。
- 收录 valkey-large-object（`TYPE` 为 `largeob-k`，`BLOB.*`）。模块还在 0.x，`RESTORE` 不可用，先按未知类型处理。
- 收录 RedisGraph、RedisGears 等已停止维护的模块类型。

---

## 七、手测

### 种子

`seed_bloom` 曾用 `or` 串联命令导致后一条被跳过，现已改为顺序执行。旧实例重跑 `python seed.py --only types` 即可。

建议再补：Trie 带 payload 且超过 5 条、空 TDigest、`NONSCALING` 的 Bloom。

### 验收

Redis 8+ 或已加载对应模块的实例：

| 键                     | 41.2 看什么                                           | 41.3 看什么             |
| ---------------------- | ----------------------------------------------------- | ----------------------- |
| `RedisME:type:bf`      | INFO 中已插入 3 个；`alice` 可能存在，`nobody` 不存在 | 新增后计数加 1          |
| `RedisME:type:cf`      | `bob` 次数为 1                                        | 重复新增、删除一份      |
| `RedisME:type:cms`     | `alice` 约为 3                                        | 累加后计数增加          |
| `RedisME:type:topk`    | 列表含 `alice` / `bob` / `张三`，`alice` 在前         | 写入超过 k 个后列表刷新 |
| `RedisME:type:tdigest` | MIN=1，MAX=9                                          | 新增数值、重置          |
| `RedisME:type:trie`    | 默认列出 3 条；前缀 `a`、`张` 命中；中文显示正常      | 新增、累加、删除        |

- Valkey：用 `valkey/valkey-bundle` 测 BloomFltr（同一个 `RedisME:type:bf`），用 Valkey 9.2+ 测 PathHash。仓库里的 `valkey/valkey:9` 不带 valkey-bloom。
- 每种类型在 RESP2、RESP3、只读连接下各看一遍；集群下抽查一种。
- 回归：已有 10 种类型的详情和新建入口不变，未知类型仍是空面板。

---

## 八、工作量（备忘）

- **41.2**：中等。新增详情组件和两个 IPC，拆开 `view`。
- **41.3**：中小。主要是 `field.rs` 分支和 `FieldAdd.vue` 表单。
- **41.4**：中小。创建参数表单和迁移手测。
- **41.5**：中大。两层浏览，读写和迁移都要覆盖。

建议顺序：41.2 的 Bloom / BloomFltr / Cuckoo / CMS → TopK → Trie → TDigest → 41.3 → 41.4。41.5 的识别一步很小，可以提前做。
