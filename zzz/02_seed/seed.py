#!/usr/bin/env python3
"""RedisME 验收样例统一入口。

默认连 127.0.0.1:6379、空密码、DB 0。只覆盖 RedisME: 前缀下脚本点名的键。
Java / PHP / Java 生态序列化 / Redisson 缺运行时则跳过并提示。
"""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

from resp import connect, log, parse_seed_args, skip

PY_GROUPS = {
    "types": "seed_types",
    "view": "seed_view",
    "gzip": "seed_gzip",
    "raw": "seed_raw",
    "charset": "seed_charset",
    "tree": "seed_tree",
    "ttl": "seed_ttl",
}
ALL_GROUPS = list(PY_GROUPS) + ["java", "php", "javaeco", "redisson"]


def main(argv: list[str]) -> int:
    host, port, password, db, only = parse_seed_args(argv)
    groups = only or ALL_GROUPS
    unknown = [g for g in groups if g not in ALL_GROUPS]
    if unknown:
        print(f"未知组: {', '.join(unknown)}；可用: {', '.join(ALL_GROUPS)}", file=sys.stderr)
        return 2

    # 先探活，避免后面每组各自报连接失败
    with connect(host, port, password, db) as redis:
        pong = redis.call("PING")
        log(f"connected {host}:{port} db={db} ping={pong!r}")

    conn_args = [host, str(port), password, "--db", str(db)]
    failed = 0
    for group in groups:
        log(f"---- {group} ----")
        try:
            if group in PY_GROUPS:
                mod = __import__(PY_GROUPS[group])
                with connect(host, port, password, db) as redis:
                    mod.seed_all(redis)
            elif group == "java":
                failed += run_java(conn_args)
            elif group == "php":
                failed += run_php(conn_args)
            elif group == "javaeco":
                failed += run_java_main("javaeco", "seed_java_eco", conn_args, min_major=17)
            elif group == "redisson":
                failed += run_java_main("redisson", "seed_redisson", conn_args, min_major=11)
        except Exception as e:
            failed += 1
            print(f"FAIL {group}: {e}", file=sys.stderr)

    if failed:
        print(f"done with {failed} failure(s)", file=sys.stderr)
        return 1
    log("done. 键前缀 RedisME:  详见 README.md")
    return 0


def run_java(conn_args: list[str]) -> int:
    javac, java = find_jdk(min_major=16)
    if not javac or not java:
        skip("java", "需要 JDK 16+（record / sealed）；本机可设 JAVA_HOME 指向 JDK 25")
        return 0
    src = HERE / "seed_java.java"
    out = HERE / ".out-java"
    out.mkdir(exist_ok=True)
    compile_cmd = [javac, "-encoding", "UTF-8", "-d", str(out), str(src)]
    log(" ".join(compile_cmd))
    r = subprocess.run(compile_cmd, cwd=HERE)
    if r.returncode != 0:
        print("FAIL java: javac 失败", file=sys.stderr)
        return 1
    run_cmd = [java, "-cp", str(out), "seed_java", *conn_args]
    log(f"{java} seed_java …")
    r = subprocess.run(run_cmd, cwd=HERE)
    return 0 if r.returncode == 0 else 1


def run_php(conn_args: list[str]) -> int:
    php = find_php()
    if not php:
        skip("php", "未找到 php，安装 PHP 8+ 后可写入 PhpSerial 样例")
        return 0
    src = HERE / "seed_php.php"
    r = subprocess.run([php, str(src), *conn_args], cwd=HERE)
    return 0 if r.returncode == 0 else 1


def run_java_main(group: str, main_class: str, conn_args: list[str], min_major: int) -> int:
    """用本目录 pom 拉依赖后编译并运行。Redisson / Java 生态序列化都走这条。"""
    javac, java = find_jdk(min_major)
    if not javac or not java:
        skip(group, f"需要 JDK {min_major}+")
        return 0
    cp = maven_classpath(java)
    if not cp:
        skip(group, "mvn dependency:build-classpath 失败，检查本机 Maven 与网络")
        return 0
    src = HERE / f"{main_class}.java"
    out = HERE / f".out-{group}"
    out.mkdir(exist_ok=True)
    r = subprocess.run(
        [javac, "-encoding", "UTF-8", "-cp", cp, "-d", str(out), str(src)],
        cwd=HERE,
    )
    if r.returncode != 0:
        print(f"FAIL {group}: javac 失败", file=sys.stderr)
        return 1
    # FST 等库在 JDK 17+ 需要打开 java.lang，否则反射失败
    run_cmd = [
        java,
        "--add-opens",
        "java.base/java.lang=ALL-UNNAMED",
        "--add-opens",
        "java.base/java.util=ALL-UNNAMED",
        "--add-opens",
        "java.base/java.util.concurrent=ALL-UNNAMED",
        "--add-opens",
        "java.base/java.io=ALL-UNNAMED",
        "--add-opens",
        "java.base/java.net=ALL-UNNAMED",
        "--add-opens",
        "java.base/java.nio=ALL-UNNAMED",
        "--add-opens",
        "java.base/java.math=ALL-UNNAMED",
        "--add-opens",
        "java.base/java.time=ALL-UNNAMED",
        "--add-opens",
        "java.base/java.text=ALL-UNNAMED",
        "--add-opens",
        "java.base/sun.nio.ch=ALL-UNNAMED",
        "-cp",
        str(out) + os.pathsep + cp,
        main_class,
        *conn_args,
    ]
    r = subprocess.run(run_cmd, cwd=HERE)
    return 0 if r.returncode == 0 else 1


def maven_classpath(java_exe: str) -> str | None:
    mvn = shutil.which("mvn") or shutil.which("mvn.cmd")
    if not mvn:
        return None
    out = HERE / ".m2-cp.txt"
    env = os.environ.copy()
    env["JAVA_HOME"] = str(Path(java_exe).resolve().parent.parent)
    r = subprocess.run(
        [
            mvn,
            "-f",
            str(HERE / "pom.xml"),
            "dependency:build-classpath",
            f"-Dmdep.outputFile={out}",
            "-DincludeScope=compile",
        ],
        cwd=HERE,
        env=env,
        capture_output=True,
        text=True,
    )
    if r.returncode != 0 or not out.is_file():
        err = (r.stderr or r.stdout or "").strip()
        if err:
            print(err, file=sys.stderr)
        return None
    text = out.read_text(encoding="utf-8").strip()
    return text or None


def find_php() -> str | None:
    """PATH 优先；Windows 上再扫 WinGet 安装目录（新装 PHP 后当前 shell 可能还没刷新 PATH）。"""
    which = shutil.which("php")
    if which:
        return which
    local = os.environ.get("LOCALAPPDATA")
    if local:
        winget = Path(local) / "Microsoft" / "WinGet" / "Packages"
        if winget.is_dir():
            found = sorted(winget.glob("PHP.PHP.*/php.exe"), reverse=True)
            if found:
                return str(found[0])
    for candidate in (Path(r"C:\php\php.exe"), Path(r"C:\tools\php\php.exe")):
        if candidate.is_file():
            return str(candidate)
    return None


def find_jdk(min_major: int) -> tuple[str | None, str | None]:
    """优先 JAVA_HOME，再扫常见 JDK 目录，最后 PATH。"""
    candidates: list[Path] = []
    home = os.environ.get("JAVA_HOME")
    if home:
        candidates.append(Path(home))
    software = Path(r"C:\software\java")
    if software.is_dir():
        candidates.extend(sorted(software.glob("jdk-25*"), reverse=True))
        candidates.extend(sorted(software.glob("jdk-21*"), reverse=True))
        candidates.extend(sorted(software.glob("jdk-17*"), reverse=True))
    which_javac = shutil.which("javac")
    which_java = shutil.which("java")
    if which_javac and which_java:
        if java_major(which_java) >= min_major:
            return which_javac, which_java

    for root in candidates:
        javac = root / "bin" / ("javac.exe" if os.name == "nt" else "javac")
        java = root / "bin" / ("java.exe" if os.name == "nt" else "java")
        if javac.is_file() and java.is_file() and java_major(str(java)) >= min_major:
            return str(javac), str(java)
    return None, None


def java_major(java_exe: str) -> int:
    try:
        r = subprocess.run([java_exe, "-version"], capture_output=True, text=True)
        text = (r.stderr or "") + (r.stdout or "")
        # openjdk version "25.0.2" / "1.8.0_422"
        for token in text.replace('"', " ").split():
            if token[0].isdigit():
                parts = token.split(".")
                if parts[0] == "1" and len(parts) > 1:
                    return int(parts[1])
                return int(parts[0])
    except OSError:
        return 0
    return 0


if __name__ == "__main__":
    # 保证同目录模块可导入
    sys.path.insert(0, str(HERE))
    raise SystemExit(main(sys.argv))
