"""把 Rust 编出来的 libdlink_desktop.so 打成可安装的 APK（不用 Gradle / Android Studio）。

流程：aapt2 link(manifest) -> 塞入 lib/arm64-v8a/libdlink_desktop.so -> zipalign -> apksigner 签名 -> 校验。

工具链复用 phone-agent 里已下好的那一套（JDK17 / build-tools android-14 / platform android-9）：
  C:/Users/z/projects/phone-agent/tools/build/toolchain

用法:
  python scripts/build_apk.py [--lib target/aarch64-linux-android/release/libdlink_desktop.so]
                              [--out dist/dlink-desktop.apk]
"""
from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOOLCHAIN = Path("C:/Users/z/projects/phone-agent/tools/build/toolchain")
BT = TOOLCHAIN / "buildtools" / "android-14"
JDK = TOOLCHAIN / "jdk" / "jdk-17.0.20.1+1"
AAPT2 = BT / "aapt2.exe"
ZIPALIGN = BT / "zipalign.exe"
APKSIGNER_JAR = BT / "lib" / "apksigner.jar"
ANDROID_JAR = TOOLCHAIN / "platform28" / "android-9" / "android.jar"
JAVA = JDK / "bin" / "java.exe"
KEYTOOL = JDK / "bin" / "keytool.exe"
# 资源（图标）与 strip：aapt2 compile 用 android/res，NDK llvm-strip 给 .so 瘦身
RES_DIR = ROOT / "android" / "res"
LLVM_STRIP = Path("D:/android/android-ndk-r27c/toolchains/llvm/prebuilt/windows-x86_64/bin/llvm-strip.exe")
KS_PASS = os.environ.get("DLINK_KS_PASS", "android")  # 可用环境变量覆盖 keystore 口令

MANIFEST = """<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="com.dlink.desktop"
    android:versionCode="1"
    android:versionName="0.1.0">
    <uses-sdk android:minSdkVersion="28" android:targetSdkVersion="28" />
    <!-- AI 请求 / 检查更新 / 读车桥 127.0.0.1:45678 都需要 INTERNET（loopback socket 也要） -->
    <uses-permission android:name="android.permission.INTERNET" />
    <uses-permission android:name="android.permission.ACCESS_NETWORK_STATE" />
    <application
        android:label="DiLink桌面"
        android:icon="@mipmap/ic_launcher"
        android:hasCode="false"
        android:extractNativeLibs="true"
        android:theme="@android:style/Theme.NoTitleBar.Fullscreen">
        <activity
            android:name="android.app.NativeActivity"
            android:label="DiLink桌面"
            android:exported="true"
            android:launchMode="singleTask"
            android:screenOrientation="landscape"
            android:configChanges="orientation|keyboard|keyboardHidden|navigation|screenSize|smallestScreenSize|screenLayout|density|uiMode"
            android:theme="@android:style/Theme.NoTitleBar.Fullscreen">
            <meta-data android:name="android.app.lib_name" android:value="dlink_desktop" />
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
            __HOME_FILTER__
        </activity>
    </application>
</manifest>
"""

# --home：额外声明 HOME + DEFAULT，使其可被设为「默认桌面」（DiLink 3.0 用 cmd package set-home-activity）
HOME_FILTER = """<intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.HOME" />
                <category android:name="android.intent.category.DEFAULT" />
            </intent-filter>"""


def run(cmd: list[str], desc: str) -> str:
    env = os.environ.copy()
    env["JAVA_HOME"] = str(JDK)
    print(f"  -> {desc}")
    p = subprocess.run([str(c) for c in cmd], capture_output=True, text=True, encoding="utf-8", errors="replace", env=env)
    out = (p.stdout or "").strip()
    err = (p.stderr or "").strip()
    if p.returncode != 0:
        print(f"     FAILED rc={p.returncode}")
        print("     " + out[-1500:])
        print("     " + err[-1500:])
        sys.exit(1)
    return out or err


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--lib", default=str(ROOT / "target/aarch64-linux-android/release/libdlink_desktop.so"))
    ap.add_argument("--out", default=str(ROOT / "dist/dlink-desktop.apk"))
    ap.add_argument("--ks", default=str(ROOT / "dist/dlink.keystore"))
    ap.add_argument("--home", action="store_true", help="生成可设为默认桌面的变体（加 HOME/DEFAULT intent-filter）")
    args = ap.parse_args()
    if args.home and args.out == str(ROOT / "dist/dlink-desktop.apk"):
        args.out = str(ROOT / "dist/dlink-desktop-home.apk")

    lib = Path(args.lib)
    out = Path(args.out)
    ks = Path(args.ks)
    if not lib.exists():
        sys.exit(f"找不到 {lib}（先 cargo build -p dlink-desktop --release --target aarch64-linux-android --features android）")
    for t in (AAPT2, ZIPALIGN, APKSIGNER_JAR, ANDROID_JAR, JAVA, KEYTOOL):
        if not t.exists():
            sys.exit(f"缺少工具: {t}")

    build = ROOT / "dist" / "build"
    build.mkdir(parents=True, exist_ok=True)
    out.parent.mkdir(parents=True, exist_ok=True)

    manifest = build / "AndroidManifest.xml"
    manifest.write_text(MANIFEST.replace("__HOME_FILTER__", HOME_FILTER if args.home else ""), encoding="utf-8")

    # 0) 图标等资源（aapt2 compile → 再做 link；没有 android/res 就跳过）
    res_zip = None
    if RES_DIR.is_dir():
        res_zip = build / "res.zip"
        res_zip.unlink(missing_ok=True)
        run([AAPT2, "compile", "--dir", RES_DIR, "-o", res_zip], "aapt2 compile（图标资源）")

    # 0.5) .so 瘦身（未 strip 的 21 MB → ~13.5 MB；不压缩存储以支持 extractNativeLibs）
    lib_use = lib
    if LLVM_STRIP.exists():
        lib_use = build / "libdlink_desktop.stripped.so"
        shutil.copyfile(lib, lib_use)
        run([LLVM_STRIP, "--strip-unneeded", lib_use], "llvm-strip --strip-unneeded")
        print(f"  .so {lib.stat().st_size/1e6:.2f} MB -> {lib_use.stat().st_size/1e6:.2f} MB")
    else:
        print("  (跳过 strip：没找到 NDK llvm-strip)")

    # 1) manifest (+资源) -> 基础 APK
    base = build / "base.apk"
    base.unlink(missing_ok=True)
    link_cmd = [AAPT2, "link", "-o", base, "-I", ANDROID_JAR, "--manifest", manifest,
                "--min-sdk-version", "28", "--target-sdk-version", "28"]
    if res_zip is not None and res_zip.exists():
        link_cmd += ["-R", res_zip, "--auto-add-overlay"]
    run(link_cmd, "aapt2 link (AndroidManifest + android.jar + res)")

    # 2) 塞入 native lib
    staged = build / "stage.apk"
    shutil.copyfile(base, staged)
    with zipfile.ZipFile(staged, "a") as zf:
        zf.write(lib_use, "lib/arm64-v8a/libdlink_desktop.so")
    print("  -> added lib/arm64-v8a/libdlink_desktop.so")

    # 3) zipalign
    aligned = build / "aligned.apk"
    run([ZIPALIGN, "-f", "-p", "4", staged, aligned], "zipalign -p 4")

    # 4) keystore（自签名调试签名，首次生成）
    if not ks.exists():
        run([KEYTOOL, "-genkeypair", "-keystore", ks, "-alias", "dlink",
             "-keyalg", "RSA", "-keysize", "2048", "-validity", "10000",
             "-storepass", KS_PASS, "-keypass", KS_PASS,
             "-dname", "CN=DiLink Desktop,O=Personal,C=CN"], "keytool 生成自签名 keystore")

    # 5) 签名
    out.unlink(missing_ok=True)
    run([JAVA, "-jar", APKSIGNER_JAR, "sign", "--ks", ks, "--ks-pass", f"pass:{KS_PASS}",
         "--key-pass", f"pass:{KS_PASS}", "--out", out, aligned], "apksigner sign")

    # 6) 校验
    v = run([JAVA, "-jar", APKSIGNER_JAR, "verify", "--verbose", "--print-certs", out], "apksigner verify")
    print("  " + v.replace("\n", "\n  ")[:900])
    badging = run([AAPT2, "dump", "badging", out], "aapt2 dump badging")
    for line in badging.splitlines():
        if line.startswith(("package:", "sdkVersion:", "launchable-activity:", "native-code:")):
            print("  " + line)
    with zipfile.ZipFile(out) as zf:
        print("  zip contents:", ", ".join(f"{i.filename}({i.file_size})" for i in zf.infolist()))
    print(f"\nAPK: {out}  ({out.stat().st_size/1024:.0f} KB)")


if __name__ == "__main__":
    main()
