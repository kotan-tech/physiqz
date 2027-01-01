import os
import signal
import sys

from . import _physiqz


def main() -> int:
    # The engine runs outside Python, so let Ctrl+C stop the process directly.
    signal.signal(signal.SIGINT, signal.SIG_DFL)
    # 'pqz update' needs to know which Python it belongs to.
    os.environ["PHYSIQZ_PYTHON"] = sys.executable or "python3"
    os.environ.setdefault("PIP_BREAK_SYSTEM_PACKAGES", "1")
    return _physiqz.cli(["physiqz", *sys.argv[1:]])


if __name__ == "__main__":
    sys.exit(main())
