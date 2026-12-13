"""Stage pinned Android tools and their license notices for Gradle."""

import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import shutil
import subprocess
import tarfile
import tempfile
import zipfile


ROOT = Path(__file__).resolve().parent.parent
ANDROID = ROOT / "android"
CACHE = ROOT / ".cache" / "published-android"
RUNTIME = ANDROID / "runtime-release"
MANIFEST = json.loads((ANDROID / "components.json").read_text(encoding="utf-8"))
ABIS = {"arm64-v8a": "aarch64-linux-android", "x86_64": "x86_64-linux-android"}


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def download(entry):
    path = CACHE / entry["file"]
    if path.is_file() and digest(path) == entry["sha256"]:
        return path
    partial = path.with_suffix(path.suffix + ".download")
    subprocess.run(
        ["curl.exe", "--fail", "--silent", "--show-error", "--location", "--retry", "2",
         "--connect-timeout", "15", "--max-time", "180", "--proto", "=https",
         "--proto-redir", "=https", entry["url"], "-o", str(partial)],
        check=True,
    )
    if digest(partial) != entry["sha256"]:
        raise ValueError(f"Unexpected checksum for {path.name}")
    partial.replace(path)
    return path


def copy_member(archive, member, target):
    with archive.extractfile(member) as source, target.open("wb") as output:
        shutil.copyfileobj(source, output)


def package_python(archive_path, abi, jni, assets, work):
    prefix = work / abi
    include = prefix / "include"
    include.mkdir(parents=True)
    with (tarfile.open(archive_path) as archive,
          zipfile.ZipFile(assets / f"python-{abi}.zip", "w", zipfile.ZIP_DEFLATED) as stdlib):
        for member in archive:
            if not member.isfile():
                continue
            relative = PurePosixPath(member.name).relative_to("prefix") if member.name.startswith("./prefix/") else None
            if relative is None:
                continue
            if relative.parts[:2] == ("include", "python3.14") and relative.suffix == ".h":
                target = include.joinpath(*relative.parts[2:])
                target.parent.mkdir(parents=True, exist_ok=True)
                copy_member(archive, member, target)
            elif relative.parts[:2] == ("lib", "python3.14"):
                with archive.extractfile(member) as stream, stdlib.open(relative.as_posix(), "w") as dest:
                    shutil.copyfileobj(stream, dest)
            elif relative.parent == PurePosixPath("lib") and (
                relative.name == "libpython3.14.so" or relative.name.endswith("_python.so")
            ):
                copy_member(archive, member, jni / relative.name)
        copy_member(archive, "./prefix/lib/python3.14/LICENSE.txt", assets / "CPython-LICENSE.txt")
    return include


def compile_executable(ndk, triple, output, args):
    compiler = ndk / "bin" / f"{triple}29-clang.cmd"
    subprocess.run(
        [str(compiler), "-O2", "-fPIE", "-pie", "-Wl,-z,max-page-size=16384", "-o", str(output), *map(str, args)],
        check=True,
    )


def copy_media(directory, abi, jni, assets):
    stage = directory / abi
    if (stage / "ABI").read_text().strip() != abi:
        raise ValueError(f"Unexpected FFmpeg ABI in {stage}")
    checksums = dict((name, sha) for sha, name in
                     (line.split() for line in (stage / "SHA256SUMS").read_text().splitlines()))
    for name in ("libffmpeg.so", "libffprobe.so"):
        path = stage / name
        if digest(path) != checksums[name]:
            raise ValueError(f"Unexpected FFmpeg checksum for {abi}/{name}")
        shutil.copyfile(path, jni / name)
    for name in ("FFmpeg-GPLv3.txt", "LAME-LGPL.txt", "x264-GPL.txt", "OpenSSL-LICENSE.txt"):
        shutil.copyfile(stage / name, assets / name)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sdk", type=Path, required=True)
    parser.add_argument("--media-dir", type=Path, required=True)
    args = parser.parse_args()
    ndk = args.sdk / "ndk" / MANIFEST["ndkVersion"]
    clang = ndk / "toolchains" / "llvm" / "prebuilt" / "windows-x86_64"
    CACHE.mkdir(parents=True, exist_ok=True)
    assets = RUNTIME / "assets"
    assets.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(download(MANIFEST["ytDlp"]), assets / "yt-dlp")
    with zipfile.ZipFile(download(MANIFEST["certificates"])) as bundle:
        (assets / "cacert.pem").write_bytes(bundle.read("certifi/cacert.pem"))
        notice = next(name for name in bundle.namelist() if name.endswith("/LICENSE"))
        (assets / "Certifi-LICENSE.txt").write_bytes(bundle.read(notice))

    with tempfile.TemporaryDirectory(prefix="engines-", dir=CACHE) as temporary:
        work = Path(temporary)
        with tarfile.open(download(MANIFEST["quickJs"])) as archive:
            archive.extractall(work, filter="data")
        quickjs = work / "quickjs-2025-04-26"
        # The downloader runs scripts and never starts the interactive QuickJS REPL.
        qjs_cli = quickjs / "qjs.c"
        repl = "js_std_eval_binary(ctx, qjsc_repl, qjsc_repl_size, 0);"
        original = qjs_cli.read_text(encoding="utf-8")
        if original.count(repl) != 1:
            raise ValueError("QuickJS command line source changed")
        qjs_cli.write_text(original.replace(repl, 'fputs("No interactive console.\\n", stderr); return 2;'),
                           encoding="utf-8")
        version = work / "quickjs-version.h"
        version.write_text('#define CONFIG_VERSION "2025-04-26"\n', encoding="ascii")
        shutil.copyfile(quickjs / "LICENSE", assets / "QuickJS-LICENSE.txt")

        for abi, triple in ABIS.items():
            jni = RUNTIME / "jniLibs" / abi
            jni.mkdir(parents=True, exist_ok=True)
            copy_media(args.media_dir, abi, jni, assets)
            include = package_python(download(MANIFEST["python"][abi]), abi, jni, assets, work)
            compile_executable(clang, triple, jni / "libpython.so", [
                "-I", include, ANDROID / "native" / "python-cli.c", jni / "libpython3.14.so",
            ])
            compile_executable(clang, triple, jni / "libnextgeny_runner.so", [
                "-Wall", "-Wextra", "-Werror", ANDROID / "native" / "runner.c",
            ])
            quickjs_sources = ("qjs.c", "quickjs.c", "dtoa.c", "libregexp.c", "libunicode.c",
                               "cutils.c", "quickjs-libc.c")
            compile_executable(clang, triple, jni / "libqjs.so", [
                "-D_GNU_SOURCE", "-include", version, *(quickjs / name for name in quickjs_sources),
                "-lm", "-ldl",
            ])

    shutil.copyfile(ndk / "NOTICE", assets / "NDK-NOTICE")
    shutil.copyfile(ROOT / "LICENSE", assets / "LICENSE")
    shutil.copyfile(ANDROID / "THIRD_PARTY_NOTICES.md", assets / "THIRD_PARTY_NOTICES.md")
    shutil.copyfile(ANDROID / "components.json", assets / "components.json")


if __name__ == "__main__":
    main()
