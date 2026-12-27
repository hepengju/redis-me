#!/usr/bin/env python3
"""其它压缩、非 UTF-8 文本、图片魔数、当前未内置的序列化。每种一条，方便看现在怎么展示。"""

from __future__ import annotations

import bz2
import lzma
import struct
import sys
import zlib

from resp import RedisCli, connect, k, log, parse_seed_args, rewrite

PLAIN = "hello RedisME 你好".encode("utf-8")

# Node zlib 对同一段明文压出的固定字节（本机 Python 无 brotli/zstd 库）
BROTLI_PLAIN = bytes.fromhex("8b098068656c6c6f2052656469734d4520e4bda0e5a5bd03")
ZSTD_PLAIN = bytes.fromhex("28b52ffd2014a1000068656c6c6f2052656469734d4520e4bda0e5a5bd")

# 最小 PNG：签名 + IHDR
PNG_MIN = bytes.fromhex(
    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de"
    "0000000c49444154789c6360f8cf00000301010018dd8d180000000049454e44ae426082"
)
JPEG_MIN = bytes.fromhex("ffd8ffe000104a46494600010100000100010000ffd9")

# protobuf: field 1 string "qa"
PROTOBUF_MIN = bytes([0x0A, 0x02, 0x71, 0x61])
# CBOR map {"a": 1}
CBOR_MAP = bytes([0xA1, 0x61, 0x61, 0x01])
# BSON {"a": 1}  int32
BSON_MAP = bytes.fromhex("0c00000010 6100 01000000 00".replace(" ", ""))
# Hessian 2.0 map {"a":1}  H + version 2.0 + M + key + value + Z
HESSIAN2_MAP = b"H\x02\x00M\x01a\x91Z"


def lz4_frame_uncompressed(data: bytes) -> bytes:
    """LZ4 Frame，单块未压缩（最高位置 1）。魔数 04 22 4D 18。"""
    magic = b"\x04\x22\x4d\x18"
    flg = 0x60  # version=01, block independent
    bd = 0x40  # 64KB
    header = bytes([flg, bd])
    hc = _xxhash32(header) >> 8 & 0xFF
    block_size = len(data) | 0x80000000
    return magic + header + bytes([hc]) + struct.pack("<I", block_size) + data + b"\x00\x00\x00\x00"


def _xxhash32(data: bytes, seed: int = 0) -> int:
    """LZ4 帧头校验用的 xxHash32，仅覆盖短头。"""
    p1, p2, p3, p4, p5 = 2654435761, 2246822519, 3266489917, 668265263, 374761393
    mask = 0xFFFFFFFF
    h = (seed + p5 + len(data)) & mask
    for b in data:
        h = (h + b * p5) & mask
        h = ((h << 11) | (h >> 21)) & mask
        h = (h * p1) & mask
    h ^= h >> 15
    h = (h * p2) & mask
    h ^= h >> 13
    h = (h * p3) & mask
    h ^= h >> 16
    return h


def snappy_framed_uncompressed(data: bytes) -> bytes:
    """framed Snappy：流标识 + uncompressed chunk(0x01)。"""
    ident = b"\xff\x06\x00sNaPpY"
    # chunk: type(1) + 3-byte LE length including crc(4) + crc + payload
    payload_len = 4 + len(data)
    header = bytes([0x01, payload_len & 0xFF, (payload_len >> 8) & 0xFF, (payload_len >> 16) & 0xFF])
    crc = b"\x00\x00\x00\x00"  # 展示用，不校验 CRC
    return ident + header + crc + data


def lzf_literal(data: bytes) -> bytes:
    """极简 LZF：全部走 literal run（长度<=32）。"""
    if not data or len(data) > 32:
        raise ValueError("lzf_literal only for 1..32 bytes")
    return bytes([len(data) - 1]) + data


def seed_all(redis: RedisCli) -> None:
    samples: list[tuple[str, bytes, str]] = [
        (k("enc", "zip", "gzip"), __import__("gzip").compress(PLAIN), "当前 Auto 会剥 Gzip"),
        (k("enc", "zip", "zlib"), zlib.compress(PLAIN), "zlib 头 78 9c，现在多半 Hex"),
        (k("enc", "zip", "deflate"), zlib.compress(PLAIN)[2:-4], "raw deflate，现在多半 Hex"),
        (k("enc", "zip", "lz4"), lz4_frame_uncompressed(PLAIN), "LZ4 frame"),
        (k("enc", "zip", "zstd"), ZSTD_PLAIN, "ZSTD"),
        (k("enc", "zip", "snappy"), snappy_framed_uncompressed(PLAIN), "framed Snappy"),
        (k("enc", "zip", "brotli"), BROTLI_PLAIN, "Brotli"),
        (k("enc", "zip", "bz2"), bz2.compress(PLAIN), "bzip2 BZh"),
        (k("enc", "zip", "xz"), lzma.compress(PLAIN), "xz"),
        (k("enc", "zip", "lzf"), lzf_literal(PLAIN[:32]), "LZF literal"),
        (k("enc", "raw", "gbk"), "中文GBK".encode("gbk"), "GBK → 现在 Hex"),
        (k("enc", "raw", "utf16le"), "你好UTF16".encode("utf-16-le"), "UTF-16 LE"),
        (k("enc", "raw", "utf16be"), "你好UTF16".encode("utf-16-be"), "UTF-16 BE"),
        (k("enc", "raw", "utf16le-bom"), "你好UTF16".encode("utf-16"), "UTF-16 BOM"),
        (k("enc", "raw", "utf8-bom"), b"\xef\xbb\xbf" + "BOM你好".encode(), "UTF-8 BOM"),
        (k("enc", "raw", "latin1"), "café".encode("latin-1"), "Latin-1"),
        (k("enc", "raw", "png"), PNG_MIN, "PNG 魔数"),
        (k("enc", "raw", "jpeg"), JPEG_MIN, "JPEG 魔数"),
        (k("enc", "raw", "protobuf"), PROTOBUF_MIN, "Protobuf 无 schema"),
        (k("enc", "raw", "hessian2"), HESSIAN2_MAP, "Hessian2"),
        (k("enc", "raw", "cbor"), CBOR_MAP, "CBOR"),
        (k("enc", "raw", "bson"), BSON_MAP, "BSON"),
        (k("enc", "raw", "kryo"), bytes([0x01, 0x00, 0x4B, 0x52, 0x59, 0x4F, 0x00, 0x01]), "裸 Kryo 占位字节"),
    ]
    for key, payload, note in samples:
        rewrite(redis, key)
        redis.set(key, payload)
        log(f"SET {key} ({len(payload)} bytes)  # {note}")


def main(argv: list[str]) -> int:
    host, port, password, db, _only = parse_seed_args(argv)
    with connect(host, port, password, db) as redis:
        seed_all(redis)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
