#!/usr/bin/env python3
"""键 TTL 与 Hash 字段 TTL（HEXPIRE，Redis ≥ 7.4）。"""

from __future__ import annotations

import sys

from resp import RedisCli, RedisError, connect, k, log, parse_seed_args, rewrite, skip


def seed_all(redis: RedisCli) -> None:
    persist = k("ttl", "string", "persist")
    rewrite(redis, persist)
    redis.set(persist, "no-expire")
    log(f"SET {persist}")

    hour = k("ttl", "string", "1h")
    rewrite(redis, hour)
    redis.set(hour, "expires-in-1h")
    redis.expire(hour, 3600)
    log(f"SET+EXPIRE {hour} 3600")

    soon = k("ttl", "string", "soon")
    rewrite(redis, soon)
    redis.set(soon, "expires-in-120s")
    redis.expire(soon, 120)
    log(f"SET+EXPIRE {soon} 120")

    hash_ttl = k("ttl", "hash", "key")
    rewrite(redis, hash_ttl)
    redis.hset(hash_ttl, "keep", "1")
    redis.expire(hash_ttl, 3600)
    log(f"HSET+EXPIRE {hash_ttl}")

    list_ttl = k("ttl", "list")
    rewrite(redis, list_ttl)
    redis.rpush(list_ttl, "a", "b")
    redis.expire(list_ttl, 3600)
    log(f"RPUSH+EXPIRE {list_ttl}")

    set_ttl = k("ttl", "set")
    rewrite(redis, set_ttl)
    redis.sadd(set_ttl, "a", "b")
    redis.expire(set_ttl, 3600)
    log(f"SADD+EXPIRE {set_ttl}")

    zset_ttl = k("ttl", "zset")
    rewrite(redis, zset_ttl)
    redis.zadd(zset_ttl, 1, "a")
    redis.expire(zset_ttl, 3600)
    log(f"ZADD+EXPIRE {zset_ttl}")

    stream_ttl = k("ttl", "stream")
    rewrite(redis, stream_ttl)
    redis.call("XADD", stream_ttl, "1-0", "event", "ttl")
    redis.expire(stream_ttl, 3600)
    log(f"XADD+EXPIRE {stream_ttl}")

    _expire_if(redis, "json", lambda key: redis.call("JSON.SET", key, "$", '{"ttl":true}'))
    _expire_if(redis, "array", lambda key: redis.call("ARSET", key, "0", "a", "b"))
    _expire_if(
        redis,
        "vset",
        lambda key: redis.call("VADD", key, "VALUES", "2", "1.0", "0.0", "elem"),
    )
    def write_ts(key: str) -> None:
        redis.call("TS.CREATE", key)
        redis.call("TS.ADD", key, "1000", "1")

    _expire_if(redis, "ts", write_ts)

    field_key = k("ttl", "hash", "field")
    rewrite(redis, field_key)
    redis.hset(field_key, "keep", "forever")
    redis.hset(field_key, "temp", "will-expire")
    redis.hset(field_key, "temp2", "also-expire")
    try:
        redis.call("HEXPIRE", field_key, "3600", "FIELDS", "2", "temp", "temp2")
        log(f"HEXPIRE {field_key} temp/temp2 3600")
    except RedisError as e:
        if redis.unknown_command(e):
            skip("ttl-field", "当前实例不支持 HEXPIRE（需 Redis ≥ 7.4）")
        else:
            raise


def _expire_if(redis: RedisCli, kind: str, write) -> None:
    """模块类型各留一条 1h TTL；命令不支持则跳过。"""
    key = k("ttl", kind)
    rewrite(redis, key)
    try:
        write(key)
        redis.expire(key, 3600)
        log(f"{kind}+EXPIRE {key}")
    except RedisError as e:
        redis.delete(key)
        if redis.unknown_command(e):
            skip(f"ttl-{kind}", f"当前实例不支持 {kind}")
        else:
            raise


def main(argv: list[str]) -> int:
    host, port, password, db, _only = parse_seed_args(argv)
    with connect(host, port, password, db) as redis:
        seed_all(redis)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
