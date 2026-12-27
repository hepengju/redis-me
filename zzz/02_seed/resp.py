#!/usr/bin/env python3
"""02_seed 共用：最小 RESP 客户端、连接参数、已知键覆盖写入。

二进制安全：键和值都可以是 bytes。复合类型重跑时先 DEL 再写，避免旧字段残留。
只动脚本点名的键，不 SCAN、不 FLUSHDB。
"""

from __future__ import annotations

import os
import socket
import sys
from typing import Any, Iterable, Sequence

# 验收键统一前缀，避免误伤其它业务键
PREFIX = "RedisME:"

# 环境变量名沿用旧种子脚本（REDIS_PROT 为历史拼写）
ENV_HOST = "REDIS_SERVER"
ENV_PORT = "REDIS_PROT"
ENV_PASSWORD = "REDIS_PASSWORD"
ENV_DB = "REDIS_DB"


def b(value: str | bytes) -> bytes:
    return value if isinstance(value, bytes) else value.encode("utf-8")


def k(*parts: str) -> str:
    """拼 RedisME: 前缀键名。"""
    return PREFIX + ":".join(parts)


class RedisError(OSError):
    """Redis 返回 -ERR。"""


class RedisCli:
    """最小 RESP 客户端：AUTH / SELECT / 常用读写；键值均可为 bytes。"""

    def __init__(self, host: str, port: int, timeout: float = 60) -> None:
        self._sock = socket.create_connection((host, port), timeout)
        self._sock.settimeout(timeout)

    def close(self) -> None:
        self._sock.close()

    def __enter__(self) -> RedisCli:
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def auth(self, password: str) -> None:
        self.call("AUTH", password)

    def select(self, db: int) -> None:
        self.call("SELECT", str(db))

    def call(self, *args: str | bytes) -> Any:
        self._write_command(*(b(a) for a in args))
        return self._read_reply()

    def pipeline(self, commands: Sequence[Sequence[str | bytes]]) -> list[Any]:
        """一次发出多条命令再按顺序读回复，用来灌长集合。"""
        for cmd in commands:
            self._write_command(*(b(a) for a in cmd))
        return [self._read_reply() for _ in commands]

    def call_ok(self, *args: str | bytes) -> None:
        reply = self.call(*args)
        if reply not in (b"OK", "OK", True):
            # SET/JSON.SET 等成功多为 +OK；个别命令回整数也算成功
            if isinstance(reply, int):
                return
            if reply == b"OK":
                return

    def delete(self, *keys: str | bytes) -> None:
        if keys:
            self.call("DEL", *keys)

    def set(self, key: str | bytes, value: str | bytes) -> None:
        self.call("SET", key, value)

    def expire(self, key: str | bytes, seconds: int) -> None:
        self.call("EXPIRE", key, str(seconds))

    def hset(self, key: str | bytes, field: str | bytes, value: str | bytes) -> None:
        self.call("HSET", key, field, value)

    def rpush(self, key: str | bytes, *values: str | bytes) -> None:
        self.call("RPUSH", key, *values)

    def sadd(self, key: str | bytes, *members: str | bytes) -> None:
        self.call("SADD", key, *members)

    def zadd(self, key: str | bytes, score: float | int | str, member: str | bytes) -> None:
        self.call("ZADD", key, str(score), member)

    def probe(self, *args: str | bytes) -> bool:
        """命令可用返回 True；unknown command 返回 False；其它错误仍抛出。"""
        try:
            self.call(*args)
            return True
        except RedisError as e:
            msg = str(e).lower()
            if "unknown command" in msg or "unknown subcommand" in msg:
                return False
            raise

    def unknown_command(self, err: BaseException) -> bool:
        msg = str(err).lower()
        return "unknown command" in msg or "unknown subcommand" in msg

    def _write_command(self, *parts: bytes) -> None:
        buf = bytearray()
        buf.extend(f"*{len(parts)}\r\n".encode("ascii"))
        for p in parts:
            buf.extend(f"${len(p)}\r\n".encode("ascii"))
            buf.extend(p)
            buf.extend(b"\r\n")
        self._sock.sendall(buf)

    def _read_reply(self) -> Any:
        line = self._readline()
        if not line:
            raise OSError("Redis connection closed")
        kind = line[:1]
        payload = line[1:]
        if kind == b"+":
            return payload
        if kind == b"-":
            raise RedisError(payload.decode("utf-8", errors="replace"))
        if kind == b":":
            return int(payload)
        if kind == b"$":
            n = int(payload)
            if n < 0:
                return None
            data = self._read_exact(n + 2)
            return data[:-2]
        if kind == b"*":
            n = int(payload)
            if n < 0:
                return None
            return [self._read_reply() for _ in range(n)]
        # RESP3 少量类型：布尔 / 空 / 双精度，种子脚本够用
        if kind == b"#":
            return payload == b"t"
        if kind == b"_":
            return None
        if kind == b",":
            return float(payload)
        if kind == b"%":
            n = int(payload)
            out = []
            for _ in range(n):
                out.append(self._read_reply())
                out.append(self._read_reply())
            return out
        raise OSError(f"unexpected Redis reply: {line!r}")

    def _readline(self) -> bytes:
        buf = bytearray()
        while True:
            ch = self._sock.recv(1)
            if not ch:
                raise OSError("Redis connection closed")
            if ch == b"\n":
                if buf.endswith(b"\r"):
                    return bytes(buf[:-1])
                return bytes(buf)
            buf.extend(ch)

    def _read_exact(self, n: int) -> bytes:
        buf = bytearray()
        while len(buf) < n:
            chunk = self._sock.recv(n - len(buf))
            if not chunk:
                raise OSError("Redis connection closed")
            buf.extend(chunk)
        return bytes(buf)


def parse_seed_args(argv: Sequence[str]) -> tuple[str, int, str, int, list[str]]:
    """解析 host port password、--db、--only。

    优先级：命令行位置参数 > 环境变量 > 默认 127.0.0.1:6379、空密码、DB 0。
    --only 为逗号分隔组名；空列表表示全部。
    """
    host = os.environ.get(ENV_HOST, "127.0.0.1")
    port = int(os.environ.get(ENV_PORT, "6379"))
    password = os.environ.get(ENV_PASSWORD, "")
    db = int(os.environ.get(ENV_DB, "0"))
    only: list[str] = []

    args = list(argv[1:])
    positional: list[str] = []
    i = 0
    while i < len(args):
        a = args[i]
        if a in ("-h", "--help"):
            print_help()
            raise SystemExit(0)
        if a == "--db":
            i += 1
            if i >= len(args):
                raise SystemExit("缺少 --db 的值")
            db = int(args[i])
        elif a.startswith("--db="):
            db = int(a.split("=", 1)[1])
        elif a == "--only":
            i += 1
            if i >= len(args):
                raise SystemExit("缺少 --only 的值")
            only = [x.strip() for x in args[i].split(",") if x.strip()]
        elif a.startswith("--only="):
            only = [x.strip() for x in a.split("=", 1)[1].split(",") if x.strip()]
        elif a.startswith("-"):
            raise SystemExit(f"未知参数: {a}")
        else:
            positional.append(a)
        i += 1

    if len(positional) > 0:
        host = positional[0]
    if len(positional) > 1:
        port = int(positional[1])
    if len(positional) > 2:
        password = positional[2]
    if len(positional) > 3:
        raise SystemExit("多余的位置参数，用法见 --help")
    return host, port, password, db, only


def print_help() -> None:
    print(
        """用法:
  python seed.py
  python seed.py 127.0.0.1 6379
  python seed.py 127.0.0.1 6379 hepengju
  python seed.py 127.0.0.1 6379 "" --db 2
  python seed.py --only types,tree,charset

默认: 127.0.0.1:6379，空密码，DB 0。
环境变量: REDIS_SERVER / REDIS_PROT / REDIS_PASSWORD / REDIS_DB
组名: types view gzip raw charset tree ttl java php redisson
"""
    )


def connect(host: str, port: int, password: str, db: int) -> RedisCli:
    redis = RedisCli(host, port)
    if password:
        redis.auth(password)
    if db:
        redis.select(db)
    else:
        # 显式切回 0，避免上一次连接停在其它库（单机）
        try:
            redis.select(0)
        except RedisError:
            # 集群通常不支持 SELECT
            pass
    return redis


def rewrite(redis: RedisCli, key: str | bytes) -> None:
    """覆盖已知键：先删再写。"""
    redis.delete(key)


def log(msg: str) -> None:
    print(msg, flush=True)


def skip(group: str, reason: str) -> None:
    print(f"skip {group}: {reason}", flush=True)


def decode_reply(value: Any) -> str:
    if isinstance(value, bytes):
        return value.decode("utf-8", errors="replace")
    return str(value)
