#!/usr/bin/env python3
"""UTF-8 / 非 UTF-8：键名、String 值、Hash 字段。非法 UTF-8 键走 bytes。"""

from __future__ import annotations

import sys

from resp import PREFIX, RedisCli, connect, k, log, parse_seed_args, rewrite

BIN_PREFIX = (PREFIX + "bin:key:").encode("ascii")


def binary_keys() -> list[tuple[bytes, str]]:
    """代表几种非法 UTF-8 形态，不必像旧脚本那样上百条。"""
    return [
        (BIN_PREFIX + b"solo:\x80", "单字节非法"),
        (BIN_PREFIX + b"trunc2:\xc2", "截断的 2 字节序列"),
        (BIN_PREFIX + b"trunc3:\xe0\x80", "截断的 3 字节序列"),
        (BIN_PREFIX + b"overlong:\xc0\x80", "overlong"),
        (BIN_PREFIX + b"mix:" + "中".encode() + b"\xff" + "文".encode(), "合法 UTF-8 夹非法字节"),
        (BIN_PREFIX + b"surrogate:\xed\xa0\x80", "代理区"),
        (BIN_PREFIX + b"long:" + bytes(range(0x80, 0x90)), "较长二进制尾巴"),
    ]


def seed_all(redis: RedisCli) -> None:
    text_keys = [
        (k("charset", "key", "ascii"), "ascii-key"),
        (k("charset", "key", "中文"), "中文键名"),
        (k("charset", "key", "emoji-🚀"), "emoji 键名"),
        (k("charset", "key", "space key"), "键名含空格"),
        (k("charset", "key", "glob*star"), "键名含 *"),
        (k("charset", "key", "glob?q"), "键名含 ?"),
        (k("charset", "key", "long", "n" * 180), "超长键名"),
        (k("charset", "val", "nul"), None),
    ]
    for key, note in text_keys:
        rewrite(redis, key)
        if key.endswith("nul"):
            redis.set(key, b"abc\x00\xff")
            log(f"SET {key} 含 NUL / 非法字节")
        else:
            redis.set(key, note or "")
            log(f"SET {key}")

    val_invalid = k("charset", "val", "invalid")
    rewrite(redis, val_invalid)
    redis.set(val_invalid, bytes([0xFF, 0xFE, 0x80, 0x81]))
    log(f"SET {val_invalid}")

    val_empty = k("charset", "val", "empty")
    rewrite(redis, val_empty)
    redis.set(val_empty, "")
    log(f"SET {val_empty}")

    hash_key = k("charset", "hash")
    rewrite(redis, hash_key)
    redis.hset(hash_key, "utf8", "中文值")
    redis.hset(hash_key, "emoji", "🚀")
    redis.hset(hash_key, "empty", "")
    redis.hset(hash_key, b"bin-field-\xff", b"bin-val-\x00\xfe")
    redis.hset(hash_key, "nul", b"a\x00b")
    log(f"HSET {hash_key} 混 UTF-8 / 空 / 二进制字段")

    list_key = k("charset", "list")
    rewrite(redis, list_key)
    redis.rpush(list_key, "中文", "🚀", b"raw\x00\xff", "")
    log(f"RPUSH {list_key}")

    set_key = k("charset", "set")
    rewrite(redis, set_key)
    redis.sadd(set_key, "中文", "🚀", b"raw\x00\xff")
    log(f"SADD {set_key}")

    zset_key = k("charset", "zset")
    rewrite(redis, zset_key)
    redis.zadd(zset_key, 1, "中文")
    redis.zadd(zset_key, 2, b"raw\x00\xff")
    log(f"ZADD {zset_key}")

    stream_key = k("charset", "stream")
    rewrite(redis, stream_key)
    redis.call("XADD", stream_key, "1-0", "msg", "中文", b"bin-field-\xff", b"bin-val-\x00\xfe")
    log(f"XADD {stream_key}")

    for key, note in binary_keys():
        rewrite(redis, key)
        redis.set(key, b"binary-keep-bytes")
        preview = key.decode("utf-8", errors="replace")
        log(f"SET {preview!r}  # {note}")


def main(argv: list[str]) -> int:
    host, port, password, db, _only = parse_seed_args(argv)
    with connect(host, port, password, db) as redis:
        seed_all(redis)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
