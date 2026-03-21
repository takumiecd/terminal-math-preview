#!/usr/bin/env python3

import os
from pathlib import Path


ROOT = Path(__file__).resolve().parent.parent
TERMATH = ROOT / "bin" / "termath"


def main() -> None:
    argv = [str(TERMATH), "__stream-to-markdown", *os.sys.argv[1:]]
    env = os.environ.copy()
    env.setdefault("TERMATH_ROOT", str(ROOT))
    os.execvpe(argv[0], argv, env)


if __name__ == "__main__":
    main()
