"""用安装目录和公开 B-rep 夹具验证网格子进程入口。"""

import hashlib
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path


def run_worker(app: Path, directory: Path, expected: int) -> subprocess.CompletedProcess:
    """在独占暂存目录运行安装后的程序，并保留退出诊断。"""
    env = dict(os.environ, TMPDIR=str(directory), TMP=str(directory), TEMP=str(directory))
    result = subprocess.run(
        [str(app), "--mesh-worker"], cwd=directory, env=env, capture_output=True, timeout=60
    )
    if result.returncode != expected:
        detail = (result.stdout + result.stderr).decode(errors="replace")
        raise RuntimeError(f"mesh worker exited {result.returncode}, expected {expected}\n{detail}")
    return result


def verify(app: Path, fixture: Path) -> None:
    """核对候选摘要、数据类型、失败回执和诊断归属。"""
    with tempfile.TemporaryDirectory(prefix="panta-package-mesh-") as temp:
        stage = Path(temp)
        request = stage / "request.json"
        source = stage / "source.brep"
        receipt = stage / "receipt.json"
        artifact = stage / "mesh.pmesh"
        request.write_text(
            json.dumps(
                {"version": 1, "request_id": stage.name, "source": "brep", "max_size_mm": 8}
            ),
            encoding="utf-8",
        )
        shutil.copyfile(fixture, source)
        run_worker(app, stage, 0)
        reply = json.loads(receipt.read_text(encoding="utf-8"))
        candidate = artifact.read_bytes()
        header = struct.Struct("<8sIBBBBQ32s")
        magic, version, kind, unit, codec, _, length, embedded = header.unpack_from(candidate)
        payload = candidate[header.size :]
        digest = hashlib.sha256(payload).digest()
        if (
            reply["version"] != 1
            or reply["request_id"] != stage.name
            or reply["outcome"]
            != {
                "status": "completed",
                "artifact": artifact.name,
                "digest": f"sha256:{digest.hex()}",
            }
            or (magic, version, kind, unit, codec) != (b"PNTMESH\0", 3, 2, 1, 1)
            or length != len(payload)
            or embedded != digest
        ):
            raise RuntimeError(f"mesh worker returned an invalid candidate or receipt: {reply}")
        artifact.unlink()
        receipt.unlink()

        source.write_bytes(b"invalid BREP")
        run_worker(app, stage, 0)
        reply = json.loads(receipt.read_text(encoding="utf-8"))
        outcome = reply["outcome"]
        if outcome["status"] != "failed" or "BREP" not in outcome["detail"] or artifact.exists():
            raise RuntimeError(f"mesh worker did not report the invalid geometry: {reply}")

        request.write_text("{}", encoding="utf-8")
        malformed = run_worker(app, stage, 2)
        if b"mesh worker" not in malformed.stderr:
            raise RuntimeError(f"missing invalid request diagnostic: {malformed.stderr!r}")
        if list(stage.glob("panta-native-crash-*.log")):
            raise RuntimeError("mesh worker created desktop crash logs in the temp root")


if __name__ == "__main__":
    package = Path(sys.argv[1]).resolve()
    if sys.platform == "darwin":
        executable = package / "panta.app/Contents/MacOS/panta"
    else:
        executable = package / "bin" / ("panta.exe" if os.name == "nt" else "panta")
    fixture = Path(__file__).parent / "fixtures/geometry/box_mm_worker.brep"
    verify(executable, fixture)
    print(f"Installed mesh worker verified: {executable}")
