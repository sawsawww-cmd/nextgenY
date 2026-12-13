"""Bundle the source archives and build instructions for the Android release."""

import argparse
import importlib.util
from pathlib import Path
import zipfile


spec = importlib.util.spec_from_file_location("engines", Path(__file__).with_name("package-android-engines.py"))
engines = importlib.util.module_from_spec(spec)
spec.loader.exec_module(engines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--media-dir", type=Path, required=True)
    args = parser.parse_args()
    project = engines.ROOT
    manifests = ("android/native/sources.tsv", "android/native/dependency-sources.tsv")
    engine_sources = []
    for manifest in manifests:
        for line in (project / manifest).read_text(encoding="utf-8").splitlines():
            sha, file, url = line.split()
            engine_sources.append({"sha256": sha, "file": file, "url": url})
    for name in ("pythonSource", "quickJs", "certificateSource", "ytDlpSource"):
        engine_sources.append(engines.MANIFEST[name])

    engines.CACHE.mkdir(parents=True, exist_ok=True)
    artifacts = project / "artifacts"
    artifacts.mkdir(exist_ok=True)
    archive = artifacts / "nextgenY-Android-sources.zip"
    partial = archive.with_suffix(".tmp")
    with zipfile.ZipFile(partial, "w", zipfile.ZIP_DEFLATED) as result:
        for component in engine_sources:
            source = engines.download(component)
            result.write(source, f"sources/{source.name}", compress_type=zipfile.ZIP_STORED)
        for name in (*manifests, "android/native/build-ffmpeg.sh",
                     "android/native/python-cli.c", "android/native/runner.c",
                     "android/components.json", "android/THIRD_PARTY_NOTICES.md",
                     "scripts/package-android-engines.py", "scripts/Prepare-Android-Engine.ps1",
                     "scripts/Build-Android.ps1", ".github/workflows/android-media.yml",
                     "docs/ANDROID.md", "LICENSE"):
            result.write(project / name, name)
        for abi in engines.ABIS:
            for name in ("ffmpeg-config.log", "compiler.txt", "SHA256SUMS"):
                result.write(args.media_dir / abi / name, f"build-records/{abi}/{name}")
        result.writestr("README.txt",
                        "Build instructions are in docs/ANDROID.md. For FFmpeg, the exact input archives\n"
                        "are in sources/, their checksums are in android/native/sources.tsv, and the\n"
                        "script is android/native/build-ffmpeg.sh. The build records include the\n"
                        "configuration and checksums of the FFmpeg and FFprobe executables.\n"
                        "The companion manifest identifies the CPython Android dependency sources\n"
                        "and build recipes, the Java HTML parser and the desugared Java library.\n\n"
                        "The rest of the nextgenY application source is in the GitHub release's\n"
                        "Source code ZIP. License texts for the packaged components are in the APK.\n")
    partial.replace(archive)
    print(f"{archive.name} {engines.digest(archive)}")


if __name__ == "__main__":
    main()
