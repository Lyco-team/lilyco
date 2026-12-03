"""lgame TUI 真机验证：pty + pyte 渲染命令选择页。
用法：/tmp/tui-venv/bin/python lgame_tui_probe.py <工作目录>
"""
import fcntl
import os
import pty
import select
import struct
import sys
import termios
import time

import pyte

CWD = sys.argv[1] if len(sys.argv) > 1 else os.getcwd()
ROWS, COLS = 30, 120


def main():
    pid, fd = pty.fork()
    if pid == 0:
        os.chdir(CWD)
        os.environ["LILYCO_GAME_ROOTS"] = os.path.expanduser("~/Games")
        os.execv("target/debug/lgame", ["target/debug/lgame", "--tui"])

    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
    screen = pyte.Screen(COLS, ROWS)
    stream = pyte.ByteStream(screen)
    os.write(fd, b"\r")  # 第一帧

    deadline = time.time() + 12
    while time.time() < deadline:
        r, _, _ = select.select([fd], [], [], 0.2)
        if r:
            try:
                data = os.read(fd, 65536)
            except OSError:
                break
            if not data:
                break
            stream.feed(data)
        text = "\n".join(screen.display)
        if any(n in text for n in ("game-list", "unpack", "launch", "stop", "status")):
            break

    os.write(fd, b"\x1b")  # Esc 退出
    time.sleep(0.4)
    try:
        os.close(fd)
    except OSError:
        pass
    try:
        os.waitpid(pid, os.WNOHANG)
    except ChildProcessError:
        pass

    text = "\n".join(screen.display)
    found = [n for n in ("game-list", "unpack", "launch", "stop", "status") if n in text]
    print("TUI commands visible:", found)
    print("---- screen (first 18 lines) ----")
    for line in screen.display[:18]:
        print(line.rstrip())
    ok = len(found) == 5
    print("TUI_PROBE", "PASS" if ok else "FAIL")
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
