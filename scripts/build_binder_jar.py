"""把 android-bridge/dlink/binder/Daemon.java 编成 dlink-binder.jar（app_process 用）。

步骤：javac(JDK17, -source/-target 8, -classpath android.jar) -> d8(--min-api 28) -> zip 成 jar(classes.dex 在根)。
工具链复用 phone-agent 的 toolchain；不需要 Android Studio / Gradle。
用法: python scripts/build_binder_jar.py
"""
from __future__ import annotations

import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TC = Path("C:/Users/z/projects/phone-agent/tools/build/toolchain")
JDK = TC / "jdk" / "jdk-17.0.20.1+1"
BT = TC / "buildtools" / "android-14"
ANDROID_JAR = TC / "platform28" / "android-9" / "android.jar"
JAVAC = JDK / "bin" / "javac.exe"
JAVA = JDK / "bin" / "java.exe"
D8_JAR = BT / "lib" / "d8.jar"
SRC = ROOT / "android-bridge" / "dlink" / "binder" / "Daemon.java"
BUILD = ROOT / "dist" / "binder-build"
OUT = ROOT / "dist" / "dlink-binder.jar"


def run(cmd: list[str], desc: str):
    print("  ->", desc)
    p = subprocess.run([str(c) for c in cmd], capture_output=True, text=True, encoding="utf-8", errors="replace")
    if p.returncode != 0:
        print(p.stdout[-2000:])
        print(p.stderr[-2000:])
        sys.exit(f"FAILED: {desc} rc={p.returncode}")
    if (p.stderr or "").strip():
        print("    " + p.stderr.strip()[:400])


def main() -> None:
    for t in (JAVAC, JAVA, D8_JAR, ANDROID_JAR, SRC):
        if not t.exists():
            sys.exit(f"缺少 {t}")
    if BUILD.exists():
        shutil.rmtree(BUILD)
    classes = BUILD / "classes"
    dex_out = BUILD / "dex"
    classes.mkdir(parents=True)
    dex_out.mkdir(parents=True)

    run([JAVAC, "-source", "8", "-target", "8", "-encoding", "UTF-8", "-nowarn",
         "-classpath", ANDROID_JAR, "-d", classes, SRC], "javac Daemon.java")

    class_files = [str(p) for p in classes.rglob("*.class")]
    run([JAVA, "-cp", D8_JAR, "com.android.tools.r8.D8", "--min-api", "28", "--release",
         "--lib", ANDROID_JAR, "--output", dex_out] + class_files, "d8 -> classes.dex")

    dex = dex_out / "classes.dex"
    if not dex.exists():
        sys.exit("没有生成 classes.dex")
    OUT.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(OUT, "w", zipfile.ZIP_STORED) as z:
        z.write(dex, "classes.dex")
    print(f"{OUT}: {OUT.stat().st_size} bytes (classes.dex {dex.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
