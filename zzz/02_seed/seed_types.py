#!/usr/bin/env python3
"""数据类型、内部编码、分页代表键。模块命令不支持则跳过该小组。"""

from __future__ import annotations

import struct
import sys

from resp import PREFIX, RedisCli, RedisError, connect, decode_reply, k, log, parse_seed_args, rewrite, skip

PAGE = 80  # 大于默认 fieldScanCount=20，方便测「加载更多」
HUGE = 9999  # 加载全部时批次数远超暂停阈值（默认每批 20，满 10 批才出暂停）
CHUNK = 400
# 默认 STRING/JSON 全量加载上限 1MB；再多 128 字节，稳定触发预览
OVERSIZE = 1024 * 1024 + 128


def seed_core_types(redis: RedisCli) -> list[str]:
    keys: list[str] = []

    def take(name: str) -> str:
        key = k("type", name)
        rewrite(redis, key)
        keys.append(key)
        return key

    key = take("string:utf8")
    redis.set(key, "hello RedisME 你好")
    log(f"SET {key}")

    key = take("string:empty")
    redis.set(key, "")
    log(f"SET {key} 空串")

    key = take("string:json")
    redis.set(key, '{"id":1,"name":"alice","tags":["qa"]}')
    log(f"SET {key}")

    key = take("string:huge")
    redis.set(key, "RedisME-oversize-" + ("x" * OVERSIZE))
    log(f"SET {key} {OVERSIZE + 16} bytes  → 峰值预览 / 内存分析")

    key = take("hash:tiny")
    redis.hset(key, "name", "alice")
    redis.hset(key, "age", "30")
    redis.hset(key, "city", "北京")
    log(f"HSET {key}")

    key = take("hash:empty-value")
    redis.hset(key, "blank", "")
    redis.hset(key, "ok", "1")
    log(f"HSET {key} 含空字段值")

    key = take("hash:page")
    for i in range(PAGE):
        redis.hset(key, f"f{i:03d}", f"v{i:03d}")
    log(f"HSET {key} ×{PAGE}")

    key = take("hash:huge")
    _hset_range(redis, key, HUGE)
    log(f"HSET {key} ×{HUGE}  → 加载全部测暂停/继续")

    key = take("hash:glob")
    redis.hset(key, "name", "alice")
    redis.hset(key, "a*b", "star-field")
    redis.hset(key, "a?b", "question-field")
    redis.hset(key, "ab", "plain-field")
    log(f"HSET {key} 字段名含 * ?")

    key = take("list:tiny")
    redis.rpush(key, "a", "b", "中文")
    log(f"RPUSH {key}")

    key = take("list:dup")
    redis.rpush(key, "a", "a", "b", "a")
    log(f"RPUSH {key} 含重复元素")

    key = take("list:page")
    redis.rpush(key, *[f"item-{i:03d}" for i in range(PAGE)])
    log(f"RPUSH {key} ×{PAGE}")

    key = take("list:huge")
    _rpush_range(redis, key, HUGE)
    log(f"RPUSH {key} ×{HUGE}")

    key = take("set:tiny")
    redis.sadd(key, "alpha", "beta", "丙")
    log(f"SADD {key}")

    key = take("set:page")
    redis.sadd(key, *[f"m{i:03d}" for i in range(PAGE)])
    log(f"SADD {key} ×{PAGE}")

    key = take("set:huge")
    _sadd_range(redis, key, HUGE)
    log(f"SADD {key} ×{HUGE}")

    key = take("zset:tiny")
    redis.zadd(key, -1, "neg")
    redis.zadd(key, 0, "zero")
    redis.zadd(key, 1.5, "mid")
    redis.zadd(key, 1.5, "mid-tie")  # 同分
    redis.zadd(key, 99, "high")
    log(f"ZADD {key} 负分/0/同分")

    key = take("zset:page")
    for i in range(PAGE):
        redis.zadd(key, i, f"z{i:03d}")
    log(f"ZADD {key} ×{PAGE}")

    key = take("zset:huge")
    _zadd_range(redis, key, HUGE)
    log(f"ZADD {key} ×{HUGE}")

    key = take("zset:inf")
    redis.zadd(key, "-inf", "minus-inf")
    redis.zadd(key, "+inf", "plus-inf")
    redis.zadd(key, 0, "zero")
    log(f"ZADD {key} ±inf")

    key = take("stream:tiny")
    redis.call("XADD", key, "1-0", "event", "login", "user", "alice")
    redis.call("XADD", key, "2-0", "event", "click", "user", "bob")
    log(f"XADD {key}")

    key = take("stream:page")
    for i in range(PAGE):
        redis.call("XADD", key, "*", "n", str(i), "msg", f"evt-{i:03d}")
    log(f"XADD {key} ×{PAGE}")

    key = take("stream:huge")
    _xadd_range(redis, key, HUGE)
    log(f"XADD {key} ×{HUGE}")

    key = take("stream:groups")
    redis.call("XADD", key, "1-0", "event", "created")
    redis.call("XADD", key, "2-0", "event", "paid")
    try:
        redis.call("XGROUP", "CREATE", key, "qa-group", "0")
    except RedisError as e:
        if "BUSYGROUP" not in str(e):
            raise
    # 读一条不 ACK，留下 pending
    redis.call("XREADGROUP", "GROUP", "qa-group", "qa-consumer", "COUNT", "1", "STREAMS", key, ">")
    try:
        redis.call("XGROUP", "CREATE", key, "qa-group-2", "0")
    except RedisError as e:
        if "BUSYGROUP" not in str(e):
            raise
    log(f"XGROUP {key} pending + 第二组 qa-group-2")

    # Hash/List/Set/ZSet/Array 删光后键会消失；空 Stream 可靠 MKSTREAM 留下
    key = take("stream:empty")
    redis.call("XGROUP", "CREATE", key, "qa-empty", "0", "MKSTREAM")
    log(f"XGROUP {key} MKSTREAM 空 Stream")

    # String 上的特殊用法：TYPE 仍是 string
    key = take("bitmap")
    redis.call("SETBIT", key, "7", "1")
    redis.call("SETBIT", key, "15", "1")
    log(f"SETBIT {key}")

    key = take("hll")
    redis.call("PFADD", key, "a", "b", "c", "a")
    log(f"PFADD {key}")

    key = take("geo")
    redis.call("GEOADD", key, "116.40", "39.90", "beijing", "121.47", "31.23", "shanghai")
    log(f"GEOADD {key}")

    return keys


def seed_object_encoding(redis: RedisCli) -> list[str]:
    """内部编码：小键走节省空间编码，大键升到通用编码。具体名字以 OBJECT ENCODING 为准。"""
    keys: list[str] = []

    def take(name: str) -> str:
        key = k("enc", "obj", name)
        rewrite(redis, key)
        keys.append(key)
        return key

    key = take("string-int")
    redis.set(key, "123456")
    key = take("string-embstr")
    redis.set(key, "short-embstr")
    key = take("string-raw")
    redis.set(key, "x" * 64)  # 超过 embstr 上限

    key = take("hash-listpack")
    redis.hset(key, "a", "1")
    redis.hset(key, "b", "2")

    key = take("hash-hashtable")
    redis.hset(key, "big", "v" * 80)  # 超过 hash-max-listpack-value

    key = take("list-listpack")
    redis.rpush(key, "a", "b", "c")

    key = take("list-quicklist")
    redis.rpush(key, *[("q" * 300) for _ in range(40)])  # 撑过 listpack 节点

    key = take("set-intset")
    redis.sadd(key, "1", "2", "3")

    key = take("set-listpack")
    redis.sadd(key, "alpha", "beta", "丙")

    key = take("set-hashtable")
    # Redis ≥ 7.2 小集合走 listpack；超过 set-max-listpack-entries（常见 128）才升 hashtable
    redis.sadd(key, *[f"member-{i:03d}" for i in range(200)])

    key = take("zset-listpack")
    redis.zadd(key, 1, "a")
    redis.zadd(key, 2, "b")

    redis.delete(k("enc", "obj", "zset-skiplist"))  # 旧键名，避免重跑残留
    key = take("zset-wide")
    # 超过 listpack 后：传统 Redis 为 skiplist，Redis 8.12 可能为 btree
    for i in range(200):
        redis.zadd(key, i, f"member-{i:03d}")

    for key in keys:
        enc = decode_reply(redis.call("OBJECT", "ENCODING", key))
        log(f"ENCODING {key} → {enc}")
    return keys


def seed_json(redis: RedisCli) -> list[str]:
    if not redis.probe("JSON.SET", k("type", "json:_probe"), "$", "1"):
        skip("json", "当前实例不支持 JSON.SET")
        redis.delete(k("type", "json:_probe"))
        return []
    redis.delete(k("type", "json:_probe"))

    keys: list[str] = []

    def put(name: str, payload: str) -> None:
        key = k("type", "json", name)
        rewrite(redis, key)
        redis.call("JSON.SET", key, "$", payload)
        keys.append(key)
        log(f"JSON.SET {key}")

    put("nested", '{"user":{"name":"张三","addr":{"city":"北京"}},"ok":true}')
    put("array", '[{"id":1},{"id":2,"name":"b"}]')
    put("scalar", '"hello-json"')
    put("number", "42")
    put("bool", "true")
    put("null", "null")
    put("empty-object", "{}")
    put("empty-array", "[]")
    put("huge", '{"mark":"RedisME-json-oversize","blob":"' + ("y" * OVERSIZE) + '"}')
    return keys


def seed_array(redis: RedisCli) -> list[str]:
    probe = k("array", "_probe")
    try:
        redis.call("ARSET", probe, "0", "x")
        redis.delete(probe)
    except RedisError as e:
        if redis.unknown_command(e):
            skip("array", "当前实例不支持 Array（需 Redis ≥ 8.8）")
            return []
        raise

    keys: list[str] = []

    def take(name: str) -> str:
        key = k("array", name)
        rewrite(redis, key)
        keys.append(key)
        return key

    key = take("tiny")
    redis.call("ARSET", key, "0", "a", "b", "c")
    log(f"ARSET {key}")

    key = take("sparse")
    redis.call("ARMSET", key, "0", "idx-0", "10", "idx-10", "100", "idx-100")
    log(f"ARMSET {key} 0/10/100")

    key = take("page")
    args: list[str] = [key, "0"]
    args.extend(f"page-{i:03d}" for i in range(PAGE))
    redis.call("ARSET", *args)
    log(f"ARSET {key} ×{PAGE}")

    key = take("huge")
    for start in range(0, HUGE, CHUNK):
        end = min(start + CHUNK, HUGE)
        args = [key, str(start)]
        args.extend(f"a-{i:04d}" for i in range(start, end))
        redis.call("ARSET", *args)
    log(f"ARSET {key} ×{HUGE}")

    key = take("lastn")
    for word in ("first", "second", "第三", "fourth"):
        redis.call("ARINSERT", key, word)
    log(f"ARINSERT {key}")

    key = take("binary")
    redis.call("ARMSET", key, "0", b"abc\x00\xff", "1", bytes(range(0, 16)))
    log(f"ARMSET {key} 二进制槽")
    return keys


def seed_vset(redis: RedisCli) -> list[str]:
    try:
        redis.call("VRANGE", k("vset", "_probe"), "-", "+", "1")
    except RedisError as e:
        if redis.unknown_command(e):
            skip("vset", "当前实例不支持 Vector Set 浏览（需 VRANGE）")
            return []
        raise

    keys: list[str] = []

    def take(name: str) -> str:
        key = k("vset", name)
        rewrite(redis, key)
        keys.append(key)
        return key

    def vadd(key: str, vector: list[float], element: str | bytes, attrs: str | None = None) -> None:
        args: list[str | bytes] = [key, "VALUES", str(len(vector))]
        args.extend(str(x) for x in vector)
        args.append(element)
        if attrs is not None:
            args.extend(["SETATTR", attrs])
        redis.call("VADD", *args)

    key = take("points")
    vadd(key, [1.0, 1.0], "pt:A")
    vadd(key, [-1.0, -1.0], "pt:B")
    vadd(key, [1.0, 0.0], "pt:E")
    log(f"VADD {key}")

    key = take("movies")
    vadd(key, [0.9, 0.1, 0.2], "blade-runner", '{"year":1982,"genre":"scifi"}')
    vadd(key, [0.1, 0.8, 0.2], "godfather", '{"year":1972,"genre":"crime"}')
    vadd(key, [0.5, 0.5, 0.5], "no-attrs")
    log(f"VADD {key} + attrs")

    key = take("page")
    for i in range(PAGE):
        vadd(key, [1.0, i / PAGE, 0.01], f"elem:{i:03d}")
    log(f"VADD {key} ×{PAGE}")

    key = take("huge")
    _vadd_range(redis, key, HUGE)
    log(f"VADD {key} ×{HUGE}  → 加载全部测暂停/继续")

    key = take("unicode")
    vadd(key, [1.0, 0.0, 0.0], "苹果")
    vadd(key, [0.2, 0.9, 0.1], "火箭🚀")
    log(f"VADD {key}")

    key = take("binary-elem")
    vadd(key, [1.0, 0.0, 0.0], b"bin\x00\xff")
    vadd(key, [0.0, 1.0, 0.0], "ascii-ok")
    log(f"VADD {key} 非 UTF-8 元素名")

    key = take("noquant")
    redis.call("VADD", key, "VALUES", "3", "1.0", "0.0", "0.0", "fp32-a", "NOQUANT")
    redis.call("VADD", key, "VALUES", "3", "0.0", "1.0", "0.0", "fp32-b", "NOQUANT")
    log(f"VADD {key} NOQUANT → f32")
    return keys


def seed_ts(redis: RedisCli) -> list[str]:
    probe = k("ts", "_probe")
    try:
        redis.call("TS.CREATE", probe)
        redis.delete(probe)
    except RedisError as e:
        if redis.unknown_command(e) or "timeseries" in str(e).lower():
            skip("ts", "当前实例不支持 TimeSeries 模块")
            return []
        raise

    keys: list[str] = []

    def take(name: str) -> str:
        key = k("ts", name)
        rewrite(redis, key)
        keys.append(key)
        return key

    key = take("tiny")
    redis.call("TS.CREATE", key)
    redis.call("TS.ADD", key, "1000", "1.5")
    redis.call("TS.ADD", key, "2000", "2.5")
    redis.call("TS.ADD", key, "3000", "3.5")
    log(f"TS.ADD {key}")

    key = take("page")
    redis.call("TS.CREATE", key)
    for i in range(PAGE):
        redis.call("TS.ADD", key, str(1_000_000 + i * 1000), str(i))
    log(f"TS.ADD {key} ×{PAGE}")

    key = take("huge")
    redis.call("TS.CREATE", key)
    _ts_madd_range(redis, key, HUGE)
    log(f"TS.MADD {key} ×{HUGE}")

    key = take("labeled")
    redis.call(
        "TS.CREATE",
        key,
        "RETENTION",
        "86400000",
        "LABELS",
        "device",
        "thermometer",
        "location",
        "lab",
    )
    redis.call("TS.ADD", key, "*", "36.5")
    log(f"TS.CREATE LABELS {key}")

    key = take("uncompressed")
    redis.call("TS.CREATE", key, "ENCODING", "UNCOMPRESSED")
    redis.call("TS.ADD", key, "1000", "1.5")
    redis.call("TS.ADD", key, "2000", "2.5")
    redis.call("TS.ADD", key, "3000", "3.5")
    log(f"TS.CREATE {key} ENCODING UNCOMPRESSED")
    return keys


def _chunks(n: int, size: int):
    start = 0
    while start < n:
        end = min(start + size, n)
        yield start, end
        start = end


def _hset_range(redis: RedisCli, key: str, n: int) -> None:
    for start, end in _chunks(n, CHUNK):
        args: list[str] = [key]
        for i in range(start, end):
            args.append(f"f{i:04d}")
            args.append(f"v{i:04d}")
        redis.call("HSET", *args)


def _rpush_range(redis: RedisCli, key: str, n: int) -> None:
    for start, end in _chunks(n, CHUNK):
        redis.rpush(key, *[f"item-{i:04d}" for i in range(start, end)])


def _sadd_range(redis: RedisCli, key: str, n: int) -> None:
    for start, end in _chunks(n, CHUNK):
        redis.sadd(key, *[f"m{i:04d}" for i in range(start, end)])


def _zadd_range(redis: RedisCli, key: str, n: int) -> None:
    for start, end in _chunks(n, CHUNK):
        args: list[str] = [key]
        for i in range(start, end):
            args.append(str(i))
            args.append(f"z{i:04d}")
        redis.call("ZADD", *args)


def _xadd_range(redis: RedisCli, key: str, n: int) -> None:
    for start, end in _chunks(n, 200):
        cmds = [("XADD", key, "*", "n", str(i), "msg", f"evt-{i:04d}") for i in range(start, end)]
        redis.pipeline(cmds)


def _vadd_range(redis: RedisCli, key: str, n: int) -> None:
    for start, end in _chunks(n, 100):
        cmds = []
        for i in range(start, end):
            cmds.append(
                ("VADD", key, "VALUES", "3", "1.0", str(i / max(n, 1)), "0.01", f"elem:{i:04d}")
            )
        redis.pipeline(cmds)


def _ts_madd_range(redis: RedisCli, key: str, n: int) -> None:
    base = 1_600_000_000_000
    for start, end in _chunks(n, 200):
        args: list[str] = []
        for i in range(start, end):
            args.extend([key, str(base + i * 1000), str(i % 1000)])
        redis.call("TS.MADD", *args)


def seed_bloom(redis: RedisCli) -> list[str]:
    keys: list[str] = []
    probe = k("type", "bf", "_probe")
    try:
        redis.call("BF.ADD", probe, "x")
        redis.delete(probe)
        key = k("type", "bf")
        rewrite(redis, key)
        redis.call("BF.ADD", key, "alice")
        redis.call("BF.ADD", key, "bob")
        redis.call("BF.ADD", key, "张三")
        log(f"BF.ADD {key}")
        keys.append(key)
    except RedisError as e:
        redis.delete(probe)
        if redis.unknown_command(e):
            skip("bf", "当前实例不支持 Bloom（需 BF.ADD）")
        else:
            raise

    def add_mod(suffix: str, *cmds: tuple[str, ...]) -> None:
        """依次执行 (命令, 参数...)，键名插在命令之后。"""
        mod_key = k("type", suffix)
        rewrite(redis, mod_key)
        try:
            for cmd, *args in cmds:
                redis.call(cmd, mod_key, *args)
            keys.append(mod_key)
            log(f"{suffix.upper()} {mod_key}")
        except RedisError as e:
            redis.delete(mod_key)
            if redis.unknown_command(e):
                skip(suffix, f"当前实例不支持 {suffix}")
            else:
                raise

    add_mod("cf", ("CF.ADD", "alice"), ("CF.ADD", "bob"))
    add_mod("cms", ("CMS.INITBYDIM", "2000", "5"), ("CMS.INCRBY", "alice", "3", "bob", "1"))
    add_mod("topk", ("TOPK.RESERVE", "5", "50", "4", "0.9"), ("TOPK.ADD", "alice", "bob", "alice", "张三"))
    add_mod("tdigest", ("TDIGEST.CREATE",), ("TDIGEST.ADD", "1", "2", "3", "9"))
    return keys


def seed_pathhash(redis: RedisCli) -> list[str]:
    """PHSET 写出 TYPE 为 pathhash 的路径哈希。无 PHSET 则跳过。"""
    probe = k("type", "pathhash", "_probe")
    try:
        redis.call("PHSET", probe, "app", "FIELDS", "1", "host", "local")
        redis.delete(probe)
    except RedisError as e:
        redis.delete(probe)
        if redis.unknown_command(e):
            skip("pathhash", "当前实例不支持 PHSET（需 Valkey 9.2+）")
            return []
        raise

    key = k("type", "pathhash")
    rewrite(redis, key)
    # 空路径、中文、二进制路径，以及超过一页的路径，方便测两层浏览
    redis.call("PHSET", key, "", "FIELDS", "1", "root", "empty-path")
    redis.call("PHSET", key, "app", "FIELDS", "2", "host", "local", "port", "8080")
    redis.call("PHSET", key, "app/api", "FIELDS", "1", "host", "api")
    redis.call("PHSET", key, "中文", "FIELDS", "1", "名", "值")
    redis.call("PHSET", key, b"\x00\xffa", "FIELDS", "1", b"\x01\x02", b"\xfe")
    for i in range(PAGE):
        redis.call("PHSET", key, f"p{i:03d}", "FIELDS", "1", "n", str(i))
    log(f"PHSET {key}")
    return [key]


def seed_trie(redis: RedisCli) -> list[str]:
    """FT.SUGADD 写出 TYPE 为 trietype0 的建议词典。无 RedisSearch 则跳过。"""
    probe = k("type", "trie", "_probe")
    try:
        redis.call("FT.SUGADD", probe, "x", "1")
        redis.delete(probe)
    except RedisError as e:
        redis.delete(probe)
        if redis.unknown_command(e):
            skip("trie", "当前实例不支持 FT.SUGADD（需 RedisSearch）")
            return []
        raise

    key = k("type", "trie")
    rewrite(redis, key)
    # 超过 FT.SUGGET 默认 5 条，并带 payload，方便看截断和表格列
    redis.call("FT.SUGADD", key, "alice", "1")
    redis.call("FT.SUGADD", key, "bob", "0.8", "PAYLOAD", "user-bob")
    redis.call("FT.SUGADD", key, "张三", "0.5")
    redis.call("FT.SUGADD", key, "alina", "2", "PAYLOAD", "user-alina")
    redis.call("FT.SUGADD", key, "alpha", "1.5")
    redis.call("FT.SUGADD", key, "alex", "1.2")
    redis.call("FT.SUGADD", key, "alan", "0.9")
    log(f"FT.SUGADD {key}")
    return [key]


def _drop_index(redis: RedisCli, name: str) -> None:
    try:
        redis.call("FT.DROPINDEX", name)
    except RedisError as e:
        if "not found" in str(e).lower() or "unknown" in str(e).lower():
            return
        raise


def seed_search(redis: RedisCli) -> list[str]:
    """只建 RedisME:idx:*，不碰库里已有的 idx:name 等索引。"""
    try:
        redis.call("FT._LIST")
    except RedisError as e:
        if redis.unknown_command(e):
            skip("search", "当前实例不支持 RedisSearch（需 FT._LIST）")
            return []
        raise

    keys: list[str] = []
    hash_idx = "RedisME:idx:hash"
    json_idx = "RedisME:idx:json"
    geo_idx = "RedisME:idx:geo"
    vec_idx = "RedisME:idx:vec"
    _drop_index(redis, hash_idx)
    _drop_index(redis, json_idx)
    _drop_index(redis, geo_idx)
    _drop_index(redis, vec_idx)

    hash_docs = [
        ("1", "alice", "user", "10"),
        ("2", "bob", "admin", "20"),
        ("3", "张三", "qa", "98.5"),
    ]
    for doc_id, name, typ, score in hash_docs:
        key = k("search", "hash", doc_id)
        rewrite(redis, key)
        redis.hset(key, "name", name)
        redis.hset(key, "type", typ)
        redis.hset(key, "score", score)
        keys.append(key)
        log(f"HSET {key}")

    redis.call(
        "FT.CREATE",
        hash_idx,
        "ON",
        "HASH",
        "PREFIX",
        "1",
        k("search", "hash") + ":",
        "SCHEMA",
        "name",
        "TEXT",
        "type",
        "TAG",
        "score",
        "NUMERIC",
        "SORTABLE",
    )
    log(f"FT.CREATE {hash_idx} ON HASH")
    redis.call("FT.SYNUPDATE", hash_idx, "qa-syn", "汽车", "轿车", "车")
    log(f"FT.SYNUPDATE {hash_idx} qa-syn")

    geo_docs = [
        ("1", "beijing", "116.40,39.90"),
        ("2", "shanghai", "121.47,31.23"),
        ("3", "广州", "113.26,23.13"),
    ]
    for doc_id, name, loc in geo_docs:
        key = k("search", "geo", doc_id)
        rewrite(redis, key)
        redis.hset(key, "name", name)
        redis.hset(key, "loc", loc)
        keys.append(key)
        log(f"HSET {key}")
    redis.call(
        "FT.CREATE",
        geo_idx,
        "ON",
        "HASH",
        "PREFIX",
        "1",
        k("search", "geo") + ":",
        "SCHEMA",
        "name",
        "TEXT",
        "loc",
        "GEO",
    )
    log(f"FT.CREATE {geo_idx} GEO")

    vec_docs = [
        ("1", "near-x", struct.pack("<2f", 0.9, 0.1)),
        ("2", "near-y", struct.pack("<2f", 0.1, 0.9)),
        ("3", "origin", struct.pack("<2f", 0.0, 0.0)),
    ]
    for doc_id, name, vec in vec_docs:
        key = k("search", "vec", doc_id)
        rewrite(redis, key)
        redis.hset(key, "name", name)
        redis.hset(key, "vec", vec)
        keys.append(key)
        log(f"HSET {key}")
    redis.call(
        "FT.CREATE",
        vec_idx,
        "ON",
        "HASH",
        "PREFIX",
        "1",
        k("search", "vec") + ":",
        "SCHEMA",
        "name",
        "TEXT",
        "vec",
        "VECTOR",
        "HNSW",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "2",
        "DISTANCE_METRIC",
        "L2",
    )
    log(f"FT.CREATE {vec_idx} VECTOR")

    json_ok = redis.probe("JSON.SET", k("search", "json", "_probe"), "$", "1")
    redis.delete(k("search", "json", "_probe"))
    if json_ok:
        json_docs = [
            ("1", '{"name":"alice","type":"user","score":10}'),
            ("2", '{"name":"bob","type":"admin","score":20}'),
            ("3", '{"name":"张三","type":"qa","score":98.5}'),
        ]
        for doc_id, payload in json_docs:
            key = k("search", "json", doc_id)
            rewrite(redis, key)
            redis.call("JSON.SET", key, "$", payload)
            keys.append(key)
            log(f"JSON.SET {key}")
        redis.call(
            "FT.CREATE",
            json_idx,
            "ON",
            "JSON",
            "PREFIX",
            "1",
            k("search", "json") + ":",
            "SCHEMA",
            "$.name",
            "AS",
            "name",
            "TEXT",
            "$.type",
            "AS",
            "type",
            "TAG",
            "$.score",
            "AS",
            "score",
            "NUMERIC",
            "SORTABLE",
        )
        log(f"FT.CREATE {json_idx} ON JSON")
    else:
        skip("search-json", "无 JSON.SET，只建 Hash 索引")
    return keys


def seed_all(redis: RedisCli) -> None:
    seed_core_types(redis)
    seed_object_encoding(redis)
    seed_json(redis)
    seed_array(redis)
    seed_vset(redis)
    seed_ts(redis)
    seed_bloom(redis)
    seed_trie(redis)
    seed_pathhash(redis)
    seed_search(redis)
    log(f"done types/encodings under {PREFIX}type:*  {PREFIX}enc:obj:*  {PREFIX}array:* …")


def main(argv: list[str]) -> int:
    host, port, password, db, _only = parse_seed_args(argv)
    with connect(host, port, password, db) as redis:
        seed_all(redis)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
