#!/usr/bin/env python3
"""树形命名空间：多层、同前缀不同类型、键与目录同名、连续分隔符、中文路径。"""

from __future__ import annotations

import sys

from resp import RedisCli, connect, k, log, parse_seed_args, rewrite


def seed_all(redis: RedisCli) -> None:
    items: list[tuple[str, str, str]] = [
        (k("tree", "org", "rd", "backend", "alice"), "string", "backend-alice"),
        (k("tree", "org", "rd", "backend", "bob"), "string", "backend-bob"),
        (k("tree", "org", "rd", "frontend", "carol"), "hash", ""),
        (k("tree", "user"), "string", "folder-and-key"),  # 既是键也是目录
        (k("tree", "user", "1001", "profile"), "hash", ""),
        (k("tree", "user", "1001", "session"), "string", "sess-1001"),
        (k("tree", "user", "1002", "profile"), "hash", ""),
        (k("tree", "mix"), "string", "mix-string"),
        (k("tree", "user::id"), "string", "consecutive-sep"),
        (k("tree", "用户", "张三"), "string", "中文路径"),
        (k("flat"), "string", "RedisME 下的单层叶子"),
        (k("slash", "a/b/c"), "string", "自定义分隔符 / 时可展开"),
        (k("dot", "a.b.c"), "string", "自定义分隔符 . 时可展开"),
        (k("cluster", "{user}", "1"), "string", "hash tag"),
        (k("cluster", "{user}", "2"), "string", "hash tag 同槽"),
    ]

    for key, typ, value in items:
        rewrite(redis, key)
        if typ == "hash":
            redis.hset(key, "name", key.split(":")[-2] if ":" in key else key)
            redis.hset(key, "kind", "profile")
        else:
            redis.set(key, value)
        log(f"{typ.upper()} {key}")

    # 同层较多兄弟，方便看树展开
    for i in range(30):
        key = k("tree", "many", f"k{i:02d}")
        rewrite(redis, key)
        redis.set(key, f"sibling-{i:02d}")
    log(f"SET {k('tree', 'many', 'k00')} … ×30")

    # 较深路径
    deep = k("tree", "deep", "a", "b", "c", "d", "e", "leaf")
    rewrite(redis, deep)
    redis.set(deep, "deep-leaf")
    log(f"SET {deep}")


def main(argv: list[str]) -> int:
    host, port, password, db, _only = parse_seed_args(argv)
    with connect(host, port, password, db) as redis:
        seed_all(redis)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
