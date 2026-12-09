"""Download, verify, and unpack the locked Linux x86_64 NVRTC wheel for CI."""

import hashlib
from pathlib import Path
import sys
import tomllib
from urllib.parse import urlsplit
from urllib.request import urlretrieve
from zipfile import ZipFile


def is_manylinux_x86_64(url):
    filename = Path(urlsplit(url).path).name
    if not filename.endswith(".whl"):
        return False
    platforms = filename.removesuffix(".whl").rsplit("-", 1)[-1].split(".")
    return any(tag.startswith("manylinux") and tag.endswith("_x86_64") for tag in platforms)


def unpack_nvrtc(lock_path, output_dir):
    with lock_path.open("rb") as lock_file:
        lock = tomllib.load(lock_file)
    name = "nvidia-cuda-nvrtc"
    packages = [package for package in lock.get("package", []) if package["name"] == name]
    if len(packages) != 1:
        raise SystemExit(f"error: expected one {name} entry in {lock_path}, found {len(packages)}")
    package, = packages
    version = package["version"]
    wheels = [wheel for wheel in package.get("wheels", []) if is_manylinux_x86_64(wheel["url"])]
    if len(wheels) != 1:
        raise SystemExit(
            f"error: expected one manylinux x86_64 wheel for {name} {version}, found {len(wheels)}"
        )
    wheel, = wheels
    algorithm, _, expected_hash = wheel["hash"].partition(":")
    if algorithm != "sha256":
        raise SystemExit(f"error: expected a locked SHA-256 for {name} {version}")

    print(f"Downloading {name} {version} from {wheel['url']}", flush=True)
    wheel_path = output_dir / "nvrtc.whl"
    urlretrieve(wheel["url"], wheel_path)
    with wheel_path.open("rb") as wheel_file:
        actual_hash = hashlib.file_digest(wheel_file, "sha256").hexdigest()
    if actual_hash != expected_hash:
        raise SystemExit(
            f"error: SHA-256 mismatch for {name} {version}: "
            f"expected {expected_hash}, got {actual_hash}"
        )
    with ZipFile(wheel_path) as archive:
        archive.extractall(output_dir)
    nvrtc_lib = output_dir / "nvidia/cu13/lib/libnvrtc.so.13"
    if not nvrtc_lib.is_file():
        raise SystemExit(f"error: {name} {version} wheel did not contain {nvrtc_lib}")
    print(f"Verified SHA-256 and unpacked {name} {version}")


if __name__ == "__main__":
    _, lock_path, output_dir = sys.argv
    unpack_nvrtc(Path(lock_path), Path(output_dir))
