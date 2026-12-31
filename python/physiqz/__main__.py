import signal
import sys

from . import _physiqz


def main() -> int:
    # The engine runs outside Python, so let Ctrl+C stop the process directly.
    signal.signal(signal.SIGINT, signal.SIG_DFL)
    return _physiqz.cli(["physiqz", *sys.argv[1:]])


if __name__ == "__main__":
    sys.exit(main())
