# RedisME 验收样例

往当前 Redis 写入一组带 `RedisME:` 前缀的代表键，方便手测类型、编码、树形、TTL 等。只覆盖脚本点名的键，不 `FLUSHDB`，也不扫删你自己加的同前缀键。

## 用法

需 Python 3.8+。Java 样例需 JDK 16+（推荐 25）。PHP 样例需 PHP 8+。Redisson 与其它 Java 序列化由本目录 `pom.xml` 经 Maven 拉依赖。

```bash
python seed.py
python seed.py 127.0.0.1 6379
python seed.py 127.0.0.1 6379 hepengju
python seed.py 127.0.0.1 6379 "" --db 2
python seed.py --only types,tree,charset
```

默认：`127.0.0.1:6379`、空密码、DB 0。  
环境变量：`REDIS_SERVER` / `REDIS_PROT` / `REDIS_PASSWORD` / `REDIS_DB`。  
`JAVA_HOME` 可指向 JDK 25。Maven 用本机 `mvn`，编译时会切到 JDK 25。

组名：`types` `view` `gzip` `raw` `charset` `tree` `ttl` `java` `php` `javaeco` `redisson`。缺模块或运行时会跳过并打印原因。

也可单独跑：`python seed_types.py …`、`java seed_java …`、`php seed_php.php …`。

## 建议打开的键

| 键                                  | 看什么                                                                                                         |
| ----------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| `RedisME:type:string:utf8`          | String 文本                                                                                                    |
| `RedisME:type:string:huge`          | 超过默认 1MB，测峰值预览；内存分析默认 100KB 也能扫到                                                          |
| `RedisME:type:hash:page`            | Hash 加载更多（80 字段）                                                                                       |
| `RedisME:type:hash:huge`            | Hash 9999 字段，加载全部后测暂停/继续；List/Set/ZSet/Stream/Array/VectorSet/TimeSeries 也有 `:huge`            |
| `RedisME:type:hash:glob`            | 字段名含 `*` `?`，测 MATCH / 精确查询                                                                          |
| `RedisME:type:zset:tiny`            | 负分 / 0 / 同分；`zset:inf` 为 ±inf                                                                            |
| `RedisME:type:stream:groups`        | 两个消费者组，其中 `qa-group` 留 pending                                                                       |
| `RedisME:type:stream:empty`         | 空 Stream（MKSTREAM）。Hash/List/Set/ZSet/Array 删光后键会消失，空 JSON 见 `json:empty-object` / `empty-array` |
| `RedisME:type:json:nested`          | JSON 类型（需模块）；`json:huge` 超过 1MB；`json:number` / `bool` / `null` 为根标量                            |
| `RedisME:type:list:dup`             | List 重复元素                                                                                                  |
| `RedisME:array:sparse`              | Array 空洞（需 ≥ 8.8）                                                                                         |
| `RedisME:vset:movies`               | Vector Set attrs / VSIM                                                                                        |
| `RedisME:vset:huge`                 | Vector Set 9999 元素，加载全部测暂停/继续                                                                      |
| `RedisME:vset:noquant`              | Vector Set `NOQUANT`，量化类型 f32                                                                             |
| `RedisME:ts:labeled`                | TimeSeries INFO；`ts:uncompressed` 为未压缩 chunk                                                              |
| `RedisME:type:bf`                   | Bloom；同组还有 `cf` / `cms` / `topk` / `tdigest`。Valkey 上 `bf` 的 TYPE 是 `bloomfltr`                       |
| `RedisME:type:trie`                 | Trie 建议词典（需 RedisSearch）；TYPE 为 `trietype0`                                                           |
| `RedisME:idx:hash`                  | RedisSearch Hash 索引，含同义词 `qa-syn`。另有 `idx:json` / `idx:geo` / `idx:vec`                              |
| `RedisME:enc:obj:string-int`        | 内部编码 int / embstr / raw；`set-hashtable`、`zset-wide` 看通用编码（8.12 的 zset 可能是 btree）              |
| `RedisME:enc:view:strjson`          | StrJson                                                                                                        |
| `RedisME:enc:pickle:person`         | Pickle 整合对象                                                                                                |
| `RedisME:enc:java:person`           | JdkSerial 整合对象                                                                                             |
| `RedisME:enc:java:record-person`    | Java record                                                                                                    |
| `RedisME:enc:java:sealed-circle`    | Java sealed                                                                                                    |
| `RedisME:enc:java:sequenced-map`    | SequencedMap                                                                                                   |
| `RedisME:enc:java:properties`       | Properties / Hashtable / EnumMap / ConcurrentHashMap                                                           |
| `RedisME:enc:php:person`            | PhpSerial 整合对象；`php:custom` 为 `C:`                                                                       |
| `RedisME:enc:pickle:proto0`         | Pickle protocol 0（文本，Auto 不认）；`proto5` 为 protocol 5                                                   |
| `RedisME:enc:view:msgpack-arr`      | MsgPack 根数组                                                                                                 |
| `RedisME:enc:gzip:utf8`             | Auto → `Gzip · UTF8`，只读                                                                                     |
| `RedisME:enc:gzip:redisson-kryo5`   | Gzip 包 Redisson；自定义编码 Auto 可显示 `Gzip · …`                                                            |
| `RedisME:enc:gzip:nested`           | 只剥一层 → `Gzip · Hex`                                                                                        |
| `RedisME:enc:zip:zstd`              | 当前多半 Hex，供以后解压                                                                                       |
| `RedisME:enc:raw:gbk`               | 非 UTF-8 文本                                                                                                  |
| `RedisME:bin:key:solo:…`            | 非法 UTF-8 键名                                                                                                |
| `RedisME:tree:user`                 | 既是键也是目录                                                                                                 |
| `RedisME:tree:user:1001:profile`    | 多层树                                                                                                         |
| `RedisME:ttl:hash:field`            | Hash 字段 TTL（需 ≥ 7.4）；`ttl:list` / `set` / `zset` / `stream` / `json` / `array` / `vset` / `ts` 为键 TTL  |
| `RedisME:charset:set`               | Set / ZSet / Stream 的中文与二进制成员                                                                         |
| `RedisME:charset:key:glob*star`     | 键名含 `*` `?`；`charset:key:long:nnn…` 为超长键名                                                             |
| `RedisME:enc:javaeco:jackson-json`  | Jackson / Fastjson2 / Gson 的 JSON 文本                                                                        |
| `RedisME:enc:javaeco:jackson-typed` | Jackson DefaultTyping，数组里带类名                                                                            |
| `RedisME:enc:javaeco:jackson-smile` | Smile / CBOR / MsgPack 二进制 JSON                                                                             |
| `RedisME:enc:javaeco:hessian2`      | Hessian2 / Kryo5 / FST / Protostuff，当前多半 Hex                                                              |
| `RedisME:enc:javaeco:hash`          | javaeco Hash 混排；同组还有 `list`                                                                             |
| `RedisME:enc:redisson:kryo5:person` | Redisson Kryo5；同组还有 marshalling。需自定义编码 Auto                                                        |

软件里「数据模拟」仍用 `redis-me-mock:`，与本套不冲突。
