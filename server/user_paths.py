"""User-writable locations, independent of the installed app bundle."""
import os
import sys
from pathlib import Path


def data_dir():
    home = Path.home()
    if sys.platform == "darwin":
        return home / "Library" / "Application Support" / "Hwacha"
    if sys.platform == "win32":
        return Path(os.environ.get("LOCALAPPDATA") or home / "AppData" / "Local") / "Hwacha"
    xdg = Path(os.environ.get("XDG_DATA_HOME", ""))
    return (xdg if xdg.is_absolute() else home / ".local" / "share") / "Hwacha"


def davidson_dir():
    override = os.environ.get("HWACHA_DAVIDSON")
    if override:
        return Path(override).expanduser()
    if sys.platform == "darwin":
        return Path.home() / "Desktop" / "davidson"
    return data_dir() / "davidson"
