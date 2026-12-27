#!/usr/bin/env python3
"""展示编码、Auto、文本高亮、Pickle 代表键（含 Person 整合对象）。"""

from __future__ import annotations

import json
import pickle
import struct
import sys
from datetime import date, datetime

from resp import RedisCli, connect, k, log, parse_seed_args, rewrite

# 与 detect-view-format / Gzip 种子共用的 java.util.TreeSet
JAVA_TREESET = bytes.fromhex(
    "aced0005737200116a6176612e7574696c2e54726565536574dd98509395ed875b030000787070770400000002740001617400016278"
)
MSGPACK_MAP = bytes([0x81, 0xA1, 0x61, 0x01])  # {a:1}
MSGPACK_ARR = bytes([0x93, 0x01, 0x02, 0x03])  # [1,2,3]
MSGPACK_STR = bytes([0xA5, 0x68, 0x65, 0x6C, 0x6C, 0x6F])  # "hello"，Auto 不认根标量


def pickle_person() -> bytes:
    person = {
        "id": 1001,
        "name": "张三",
        "active": True,
        "score": 98.5,
        "birthday": date(1990, 1, 15),
        "created_at": datetime(2024, 6, 1, 10, 0, 0),
        "role": "admin",
        "address": {"city": "北京", "zip": "100000"},
        "tags": ["redis", "qa"],
        "attrs": {"level": 3},
        "payload": b"abc\x00\xff",
        "nickname": None,
    }
    return pickle.dumps(person, protocol=4)


def seed_all(redis: RedisCli) -> None:
    samples: list[tuple[str, bytes, str]] = [
        (k("enc", "view", "utf8"), "plain utf8 你好".encode(), "UTF8"),
        (k("enc", "view", "empty"), b"", "空串 → UTF8"),
        (k("enc", "view", "json"), b'{"name":"view","n":1}', "JSON 高亮"),
        (
            k("enc", "view", "yaml"),
            b"---\nname: redis-me\nport: 6379\ntags:\n  - qa\n  - seed\n",
            "YAML 高亮",
        ),
        (k("enc", "view", "xml"), b"<root><name>redis-me</name></root>\n", "XML 高亮"),
        (
            k("enc", "view", "markdown"),
            "# RedisME QA\n\n- **seed** data\n- [docs](https://example.com)\n",
            "Markdown 高亮",
        ),
        (
            k("enc", "view", "properties"),
            b"redis_version:8.0.0\nos:Windows\nconnected_clients:1\n",
            "properties / INFO 高亮",
        ),
        (k("enc", "view", "ini"), b"[server]\nport=6379\nbind=127.0.0.1\n", "INI 高亮"),
        (
            k("enc", "view", "strjson"),
            json.dumps(json.dumps({"a": 1}, separators=(",", ":"))).encode(),
            "StrJson",
        ),
        (k("enc", "view", "msgpack"), MSGPACK_MAP, "MsgPack map"),
        (k("enc", "view", "msgpack-arr"), MSGPACK_ARR, "MsgPack array"),
        (k("enc", "view", "msgpack-str"), MSGPACK_STR, "MsgPack 根字符串，Auto 不认"),
        (
            k("enc", "view", "vector32"),
            struct.pack("<8f", 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8),
            "Vector32",
        ),
        (k("enc", "view", "hex"), bytes([0xFF, 0xFE, 0x00, 0x01]), "Hex"),
        (k("enc", "view", "java-treeset"), JAVA_TREESET, "JdkSerial 代表"),
        (k("enc", "pickle", "int"), pickle.dumps(42, protocol=4), "Pickle int"),
        (k("enc", "pickle", "proto0"), pickle.dumps({"k": "proto0", "n": 1}, protocol=0), "Pickle protocol 0 文本协议，Auto 不认"),
        (k("enc", "pickle", "proto5"), pickle.dumps({"k": "proto5", "zh": "中文"}, protocol=5), "Pickle protocol 5"),
        (k("enc", "pickle", "person"), pickle_person(), "Pickle Person 整合"),
        (k("enc", "raw", "php-scalar"), b's:5:"hello";', "PhpSerial 标量根，Auto 不认"),
        (
            k("enc", "raw", "spring-jackson"),
            b'{"@class":"com.demo.Person","id":1001,"name":"Zhang"}',
            "Spring Jackson 带 @class 的 JSON 文本",
        ),
        (
            k("enc", "raw", "jwt"),
            b"eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6IlFBIIn0.signature",
            "JWT 文本",
        ),
    ]

    for key, payload, note in samples:
        rewrite(redis, key)
        redis.set(key, payload)
        log(f"SET {key}  # {note}")

    hash_key = k("enc", "pickle", "hash")
    rewrite(redis, hash_key)
    redis.hset(hash_key, "person", pickle_person())
    redis.hset(hash_key, "plain-utf8", "新增字段")
    log(f"HSET {hash_key} person=Pickle, plain-utf8=UTF8")

    list_key = k("enc", "pickle", "list")
    rewrite(redis, list_key)
    redis.rpush(list_key, pickle.dumps("hello-list", protocol=4), pickle_person(), "纯文本元素")
    log(f"RPUSH {list_key}")


def main(argv: list[str]) -> int:
    host, port, password, db, _only = parse_seed_args(argv)
    with connect(host, port, password, db) as redis:
        seed_all(redis)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
