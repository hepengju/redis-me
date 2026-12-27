#!/usr/bin/env python3
"""Gzip 剥壳代表键。Auto 只剥一层；剥过后只读。"""

from __future__ import annotations

import gzip
import json
import pickle
import sys

from resp import RedisCli, connect, k, log, parse_seed_args, rewrite

JAVA_TREESET = bytes.fromhex(
    "aced0005737200116a6176612e7574696c2e54726565536574dd98509395ed875b030000787070770400000002740001617400016278"
)
MSGPACK_MAP = bytes([0x81, 0xA1, 0x61, 0x01])
PHP_ARR = b'a:1:{s:1:"a";i:1;}'


def gz(payload: bytes) -> bytes:
    return gzip.compress(payload)


def seed_all(redis: RedisCli) -> None:
    pickle_obj = pickle.dumps({"k": "gzip-pickle", "n": 1, "zh": "中文"}, protocol=4)
    strjson = json.dumps(json.dumps({"a": 1}, separators=(",", ":"))).encode("utf-8")
    samples: list[tuple[str, bytes, str]] = [
        (k("enc", "gzip", "utf8"), gz("hello gzip 你好".encode()), "Gzip · UTF8"),
        (k("enc", "gzip", "json"), gz(b'{"name":"gzip","n":1}'), "Gzip · UTF8（普通 JSON）"),
        (k("enc", "gzip", "strjson"), gz(strjson), "Gzip · StrJson"),
        (k("enc", "gzip", "pickle"), gz(pickle_obj), "Gzip · Pickle"),
        (k("enc", "gzip", "java"), gz(JAVA_TREESET), "Gzip · JdkSerial"),
        (k("enc", "gzip", "php"), gz(PHP_ARR), "Gzip · PhpSerial"),
        (k("enc", "gzip", "msgpack"), gz(MSGPACK_MAP), "Gzip · MsgPack"),
        (k("enc", "gzip", "hex"), gz(bytes([0xFF, 0xFE, 0x00, 0x01])), "Gzip · Hex"),
        (k("enc", "gzip", "empty"), gz(b""), "Gzip · UTF8（空内层）"),
        (k("enc", "gzip", "nested"), gz(gz(b"hello-nested")), "只剥一层 → Gzip · Hex"),
        (k("enc", "gzip", "corrupt"), bytes([0x1F, 0x8B, 0x08]) + b"\x00" * 16, "魔数对但解不开 → Hex"),
        (k("enc", "gzip", "plain"), "plain-not-gzip 对照".encode(), "无壳 → UTF8"),
    ]
    for key, payload, note in samples:
        rewrite(redis, key)
        redis.set(key, payload)
        log(f"SET {key}  # {note}")

    hash_key = k("enc", "gzip", "hash")
    rewrite(redis, hash_key)
    redis.hset(hash_key, "utf8", gz("hash-gzip-utf8".encode()))
    redis.hset(hash_key, "pickle", gz(pickle_obj))
    redis.hset(hash_key, "plain-utf8", "新增字段")
    log(f"HSET {hash_key}")

    list_key = k("enc", "gzip", "list")
    rewrite(redis, list_key)
    redis.rpush(list_key, gz("hello-list".encode()), gz(pickle.dumps(42, protocol=4)), "纯文本元素")
    log(f"RPUSH {list_key}")

    set_key = k("enc", "gzip", "set")
    rewrite(redis, set_key)
    redis.sadd(set_key, gz("member-a".encode()), b"utf8-member")
    log(f"SADD {set_key}")

    zset_key = k("enc", "gzip", "zset")
    rewrite(redis, zset_key)
    redis.zadd(zset_key, 1.0, gz("z-low".encode()))
    redis.zadd(zset_key, 9.0, b"z-utf8")
    log(f"ZADD {zset_key}")


def main(argv: list[str]) -> int:
    host, port, password, db, _only = parse_seed_args(argv)
    with connect(host, port, password, db) as redis:
        seed_all(redis)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
