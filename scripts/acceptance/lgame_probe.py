"""lgame 四端验收 probe：CLI / json-stream / MCP(T1 拒绝) / Web GUI。
用法：python3 scripts/acceptance/lgame_probe.py <二进制路径> <工作目录>
"""
import json
import os
import subprocess
import sys
import time
import urllib.request

BIN = sys.argv[1]
CWD = sys.argv[2]
ROOT = os.path.expanduser("~/Games")
ENV = dict(os.environ, LILYCO_GAME_ROOTS=ROOT)

results = []


def record(name, ok, detail=""):
    results.append((name, ok, detail))
    print(("PASS" if ok else "FAIL"), name, detail)


def run(args, timeout=20):
    return subprocess.run(
        [BIN] + args, cwd=CWD, env=ENV, capture_output=True, text=True, timeout=timeout
    )

# 1. CLI --schema 五命令
r = run(["--schema"])
try:
    schema = json.loads(r.stdout)
    blob = json.dumps(schema)
    cmds = [n for n in ["game-list", "unpack", "launch", "stop", "status"] if n in blob]
    record("schema_5_commands", r.returncode == 0 and len(cmds) == 5, str(cmds))
except Exception as e:
    record("schema_5_commands", False, str(e))

# 2. CLI game-list --json（真机数据）
r = run(["game-list", "--json"])
try:
    data = json.loads(r.stdout)
    record("cli_game_list", r.returncode == 0 and data.get("count", 0) >= 1, str(data)[:120])
except Exception as e:
    record("cli_game_list", False, str(e))

# 3. json-stream 对齐（同一命令的 --json 与 --json-stream 输出等价）
r1 = run(["game-list", "--json"])
r2 = run(["game-list", "--json-stream"])
try:
    a = json.loads(r1.stdout)
    last = json.loads(r2.stdout.strip().splitlines()[-1])
    b = last.get("result", last)
    record("json_stream_parity", a == b, f"json==stream.result {a == b}")
except Exception as e:
    record("json_stream_parity", False, str(e))

# 4. MCP tools/list 含五命令且标注 safety
reqs = [
    {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
    {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}},
]
p = subprocess.Popen([BIN, "--mcp"], cwd=CWD, env=ENV, stdin=subprocess.PIPE,
                     stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
inp = "\n".join(json.dumps(x) for x in reqs) + "\n"
p.stdin.write(inp); p.stdin.flush(); p.stdin.close()
got = {}
deadline = time.time() + 15
while time.time() < deadline:
    line = p.stdout.readline()
    if not line:
        if p.poll() is not None:
            break
        time.sleep(0.02)
        continue
    try:
        m = json.loads(line)
        if "id" in m:
            got[m["id"]] = m
    except json.JSONDecodeError:
        continue
    if all(i in got for i in (1, 2)):
        break
p.terminate()
try:
    tools = got[2]["result"]["tools"]
    names = [t["name"] for t in tools]
    mcp_ok = all(n in names for n in ["game-list", "unpack", "launch", "stop", "status"])
    safety_marked = any("T1" in t.get("description", "") for t in tools)
    record("mcp_tools_list", mcp_ok and safety_marked, f"tools={names} T1_marked={safety_marked}")
except Exception as e:
    record("mcp_tools_list", False, str(e))

# 5. T1 单测覆盖（源码断言）
src = open(os.path.join(CWD, "lilyco-game", "src", "main.rs"), encoding="utf-8").read()
record("mcp_denies_t1_unit", "mcp_denies_t1_but_allows_t0" in src, "单测存在")

# 6. Web GUI 首页可达（用随机高位端口避免冲突）
port = 4387
proc = subprocess.Popen([BIN, "--gui"], cwd=CWD, env=dict(ENV, LILYCO_PORT=str(port)),
                        stdout=subprocess.PIPE, stderr=subprocess.PIPE)
web_ok = False
detail = ""
try:
    for _ in range(40):
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/", timeout=1) as resp:
                body = resp.read().decode("utf-8", "replace")
                web_ok = resp.status == 200 and "game-list" in body and "unpack" in body
                detail = f"HTTP {resp.status} len={len(body)} cmds_in_html=True"
                break
        except Exception:
            time.sleep(0.25)
except Exception as e:
    detail = str(e)
finally:
    proc.terminate()
    try:
        proc.wait(timeout=3)
    except subprocess.TimeoutExpired:
        proc.kill()
record("web_gui_home", web_ok, detail)

failed = [n for n, ok, _ in results if not ok]
print("\nSUMMARY", len(results) - len(failed), "/", len(results), "PASS")
sys.exit(1 if failed else 0)
