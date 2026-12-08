#!/usr/bin/env python3
"""在隔离临时目录中回归 Linux 前置安装器的归档缓存边界。"""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile


ACTION = Path(__file__).resolve().parent
INSTALLER = ACTION / "install.sh"
PACKAGE = (ACTION / "packages.txt").read_text().splitlines()[0]
FRESH = b"fresh package archive"
STALE = b"stale package archive"
assert len(FRESH) == len(STALE)
FRESH_SHA = hashlib.sha256(FRESH).hexdigest()
STALE_SHA = hashlib.sha256(STALE).hexdigest()
ARCHIVE = f"{PACKAGE}_2%3a1.0~u+1_amd64.deb"

MOCK = r'''#!/usr/bin/env python3
import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile

name = Path(sys.argv[0]).name
args = sys.argv[1:]
env = os.environ
state = Path(env["TEST_STATE"])
scenario = env["SCENARIO"]
if name == "dpkg-query":
    print("installed")
    raise SystemExit(0 if scenario == "preinstalled" else 1)
if name == "mktemp":
    if args == ["-d", "/tmp/panta-apt.XXXXXX"]:
        print(tempfile.mkdtemp(prefix="panta-apt.", dir=state))
    else:
        template = Path(args[0])
        descriptor, path = tempfile.mkstemp(prefix=template.name.removesuffix("XXXXXX"),
                                            dir=template.parent)
        os.close(descriptor)
        print(path)
    raise SystemExit(0)
if name == "sudo":
    assert args[0] == "-n"
    os.execvp(args[1], args[1:])
if name == "timeout":
    assert args[:3] == ["--signal=TERM", "--kill-after=5s", "60s"]
    os.execvp(args[3], args[3:])
if name == "unshare":
    assert args[:5] == ["--mount", "--propagation", "private", "--", "bash"]
    child_env = env | {"MOCK_PRIVATE_MOUNT": "yes"}
    os.execvpe(args[4], args[4:], child_env)
if name == "mount":
    assert env.get("MOCK_PRIVATE_MOUNT") == "yes"
    assert args[:2] == ["--bind", "--"]
    source, target = Path(args[2]), Path(args[3])
    assert target == Path(env["MOCK_MIRROR_SOURCE"])
    lines = source.read_text().splitlines()
    assert lines == ["https://archive.ubuntu.com/ubuntu/ priority:2",
                     "https://security.ubuntu.com/ubuntu/ priority:3"]
    with (state / "mounts").open("a") as log:
        log.write("private\n")
    raise SystemExit(0)
if name != "apt-get":
    raise AssertionError(name)

archive_arg = next(arg for arg in args if arg.lower().startswith("dir::cache::archives="))
archive_dir = Path(archive_arg.split("=", 1)[1])
if "update" in args:
    kind = "update"
elif "--print-uris" in args:
    kind = "plan"
elif "--download-only" in args:
    kind = "download"
elif "--no-download" in args:
    kind = "install"
else:
    raise AssertionError(args)

staged = archive_dir / env["ARCHIVE"]
with (state / "calls").open("a") as log:
    log.write(json.dumps({"kind": kind, "staged": staged.read_bytes().hex() if staged.is_file() else None,
                          "args": args}) + "\n")

refreshed = (state / "refreshed").exists()
build = bytes.fromhex(env["FRESH"] if refreshed or scenario != "refresh_hit" else env["STALE"])
if kind == "plan":
    if scenario == "plan_failure":
        raise SystemExit(100)
    digest = hashlib.sha256(build).hexdigest()
    print(f"'https://example.test/archive' {env['ARCHIVE']} {len(build)} SHA256:{digest}")
    raise SystemExit(0)
if kind == "update":
    assert "--error-on=any" in args
    (state / "refreshed").touch()
    raise SystemExit(0)
assert "DPkg::Lock::Timeout=15" in args and env["PACKAGE"] in args
if kind == "download":
    if scenario == "refresh_hit" and not refreshed:
        raise SystemExit(124)
    if scenario == "mirror_retry" and not refreshed:
        raise SystemExit(124)
    if not staged.exists():
        staged.write_bytes(build)
elif kind == "install":
    assert staged.read_bytes() == bytes.fromhex(env["FRESH"])
'''


def run_case(name, expected_calls, *, cache=None, mirror_list=None):
    with tempfile.TemporaryDirectory(prefix="panta-prereqs-fixture-") as temporary:
        root = Path(temporary)
        bin_dir = root / "bin"
        bin_dir.mkdir()
        for tool in ("dpkg-query", "mktemp", "sudo", "timeout", "unshare", "mount", "apt-get"):
            executable = bin_dir / tool
            executable.write_text(MOCK)
            executable.chmod(0o755)

        cache_dir = root / "cache"
        cache_dir.mkdir()
        if cache == "good":
            (cache_dir / f"{FRESH_SHA}.deb").write_bytes(FRESH)
        elif cache == "same_size_bad":
            (cache_dir / f"{FRESH_SHA}.deb").write_bytes(STALE)
        elif cache == "refresh_hit":
            (cache_dir / f"{STALE_SHA}.deb").write_bytes(STALE)
            (cache_dir / f"{FRESH_SHA}.deb").write_bytes(FRESH)

        installer = INSTALLER
        mirror_source = root / "apt-mirrors.txt"
        if mirror_list is not None:
            mirror_source.write_text(mirror_list)
            installer = root / "install.sh"
            installer.write_text(INSTALLER.read_text().replace(
                "/etc/apt/apt-mirrors.txt", str(mirror_source)))
            (root / "packages.txt").write_text((ACTION / "packages.txt").read_text())

        output = root / "github-output"
        output.touch()
        env = os.environ | {
            "PATH": str(bin_dir) + os.pathsep + os.environ["PATH"],
            "TEST_STATE": str(root),
            "SCENARIO": name,
            "ARCHIVE": ARCHIVE,
            "PACKAGE": PACKAGE,
            "FRESH": FRESH.hex(),
            "STALE": STALE.hex(),
            "PANTA_APT_DEB_CACHE": str(cache_dir) if cache else "",
            "PANTA_APT_SAVE_CACHE": "false",
            "GITHUB_OUTPUT": str(output),
            "TMPDIR": str(root),
            "RUNNER_ENVIRONMENT": "github-hosted" if mirror_list is not None else "self-hosted",
            "MOCK_MIRROR_SOURCE": str(mirror_source),
        }
        result = subprocess.run(["bash", str(installer)], cwd=root, env=env,
                                capture_output=True, text=True, timeout=12)
        calls_path = root / "calls"
        calls = [json.loads(line) for line in calls_path.read_text().splitlines()] if calls_path.exists() else []
        kinds = [call["kind"] for call in calls]
        assert result.returncode == 0, (name, result.returncode, result.stdout, result.stderr, calls)
        assert kinds == expected_calls, (name, kinds, expected_calls, result.stderr)
        assert not list(root.glob("panta-apt.*")), (name, "installer temp directory leaked")
        if name == "warm":
            assert calls[1]["staged"] == FRESH.hex()
        if name == "same_size_bad":
            assert calls[1]["staged"] is None
        if name == "refresh_hit":
            assert [call["staged"] for call in calls if call["kind"] == "download"] == [STALE.hex(), FRESH.hex()]
        if mirror_list is not None:
            assert mirror_source.read_text() == mirror_list
            assert (root / "mounts").read_text().splitlines() == ["private"] * 3
        print(f"PASS {name}: {kinds}")


MIRRORS = ("http://region.archive.ubuntu.com/ubuntu/ priority:1\n"
           "https://archive.ubuntu.com/ubuntu/ priority:2\n"
           "https://security.ubuntu.com/ubuntu/ priority:3\n")

run_case("preinstalled", [])
run_case("warm", ["plan", "download", "install"], cache="good")
run_case("same_size_bad", ["plan", "download", "install"], cache="same_size_bad")
run_case("plan_failure", ["plan", "download", "install"], cache="good")
run_case("refresh_hit", ["plan", "download", "update", "plan", "download", "install"], cache="refresh_hit")
run_case("mirror_retry", ["download", "update", "download", "install"], mirror_list=MIRRORS)
