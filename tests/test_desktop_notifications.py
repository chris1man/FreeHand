"""The notice card's chime, scheduled on a recording stand-in for Web Audio; no sound device."""
from pathlib import Path
import shutil
import subprocess

import pytest


def test_notice_chime_is_a_short_falling_pair_of_struck_notes():
    node = shutil.which("node")
    if not node:
        pytest.skip("Node is not installed")
    script = Path(__file__).with_name("desktop_notice_sound.js")
    result = subprocess.run([node, str(script)], capture_output=True, text=True, timeout=15)
    assert result.returncode == 0, result.stdout + result.stderr
    assert result.stdout == "ok\n"
