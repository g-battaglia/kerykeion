"""Test resource defaults and bounded-process cleanup without large allocations."""

import os
from pathlib import Path
import signal
import subprocess
import time
import sys

import psutil
import pytest

from tools import run_resource_limited
from tools import run_python_tests
from tools.rust_core.differential import execution_mode
from tools.run_resource_limited import LIMIT_EXIT_CODE, main, run_command

ROOT = Path(__file__).resolve().parents[2]


def test_native_method_runner_is_serial_by_default():
    assert run_python_tests.terminal_group.__kwdefaults__["jobs"] == 1
    with pytest.raises(ValueError, match="positive"):
        run_python_tests.terminal_group(None, None, None, None, jobs=0)


def test_differentials_need_explicit_parallel_request_and_independent_resources():
    assert execution_mode({"independent_processes": True}) is False
    assert execution_mode({"independent_processes": True}, parallel=True) is True
    with pytest.raises(ValueError, match="independent_processes"):
        execution_mode({}, parallel=True)


def test_command_exit_code_and_output_are_preserved(capfd):
    result = run_command(
        [sys.executable, "-c", "print('child output'); raise SystemExit(7)"],
        rss_limit_bytes=256 * 2**20,
    )
    assert result.returncode == 7
    assert not result.limit_exceeded
    assert "child output" in capfd.readouterr().out


@pytest.mark.skipif(os.name != "posix", reason="POSIX process-group cleanup contract")
def test_combined_child_memory_stops_the_whole_tree(tmp_path):
    child_pid_file = tmp_path / "child.pid"
    code = """
import os, signal, subprocess, sys, time
signal.signal(signal.SIGTERM, signal.SIG_IGN)
child = subprocess.Popen([sys.executable, '-c',
    'import signal,time; signal.signal(signal.SIGTERM,signal.SIG_IGN); data=bytearray(16*2**20); time.sleep(30)'])
with open(sys.argv[1], 'w') as out:
    out.write(str(child.pid))
data = bytearray(16*2**20)
time.sleep(30)
"""
    # Each process stays small; the combined RSS must trigger the limit. This
    # exercises forced cleanup without reproducing gigabyte ephemeris loads.
    result = run_command(
        [sys.executable, "-c", code, str(child_pid_file)],
        rss_limit_bytes=38 * 2**20,
        interval=0.02,
    )
    assert result.returncode == LIMIT_EXIT_CODE
    assert result.limit_exceeded
    assert result.peak_rss > 38 * 2**20
    pid = int(child_pid_file.read_text())
    try:
        process = psutil.Process(pid)
        assert process.status() == psutil.STATUS_ZOMBIE
    except psutil.NoSuchProcess:
        pass


@pytest.mark.parametrize("limit, interval", [(0, 0.1), (1, 0)])
def test_invalid_limits_fail_before_starting_a_command(limit, interval):
    with pytest.raises(ValueError, match="positive"):
        run_command(["must-not-run"], rss_limit_bytes=limit, interval=interval)


def test_missing_executable_has_a_clear_nonzero_exit(monkeypatch, capsys):
    monkeypatch.setattr(sys, "argv", ["watchdog", "--", "executable-that-does-not-exist-kerykeion"])
    assert main() == 127
    assert "Cannot start command" in capsys.readouterr().err


@pytest.mark.skipif(os.name != "posix", reason="POSIX signal and process-group cleanup")
def test_cancelling_the_watchdog_stops_its_command(tmp_path):
    pid_file = tmp_path / "command.pid"
    command = "import os,sys,time; open(sys.argv[1], 'w').write(str(os.getpid())); time.sleep(30)"
    wrapper = subprocess.Popen(
        [
            sys.executable,
            str(ROOT / "tools" / "run_resource_limited.py"),
            "--",
            sys.executable,
            "-c",
            command,
            str(pid_file),
        ]
    )
    try:
        deadline = time.monotonic() + 5
        while not (pid_file.exists() and pid_file.stat().st_size) and time.monotonic() < deadline:
            time.sleep(0.02)
        assert pid_file.exists()
        child_pid = int(pid_file.read_text())
        wrapper.send_signal(signal.SIGTERM)
        assert wrapper.wait(timeout=5) == 128 + signal.SIGTERM
        assert not psutil.pid_exists(child_pid)
    finally:
        if wrapper.poll() is None:
            wrapper.terminate()
            try:
                wrapper.wait(timeout=5)
            except subprocess.TimeoutExpired:
                wrapper.kill()
                wrapper.wait()
        if pid_file.exists() and pid_file.stat().st_size:
            try:
                psutil.Process(int(pid_file.read_text())).kill()
            except psutil.NoSuchProcess:
                pass


@pytest.mark.skipif(os.name != "posix", reason="POSIX signal exit status")
def test_child_signal_uses_the_conventional_shell_status(monkeypatch, capsys):
    monkeypatch.setattr(sys, "argv", ["watchdog", "--", "stubbed-command"])
    monkeypatch.setattr(
        run_resource_limited, "run_command", lambda *args, **kwargs: run_resource_limited.RunResult(-signal.SIGTERM, 0)
    )
    assert main() == 128 + signal.SIGTERM
    assert "terminated by signal" in capsys.readouterr().err
