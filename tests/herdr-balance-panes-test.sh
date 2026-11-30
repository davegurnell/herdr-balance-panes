#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
tmpdir="$(mktemp -d)"
trap 'rm -rf "$tmpdir"' EXIT

socket="$tmpdir/herdr.sock"
log="$tmpdir/requests.log"
: >"$log"

python3 - "$socket" "$log" <<'PY' &
import json
import os
import socket
import sys
import threading

sock_path, log_path = sys.argv[1], sys.argv[2]
if os.path.exists(sock_path):
    os.unlink(sock_path)

server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
server.bind(sock_path)
server.listen(8)
os.chmod(sock_path, 0o600)

layout = {
    "workspace_id": "w1",
    "tab_id": "w1:t1",
    "zoomed": False,
    "focused_pane_id": "w1:p1",
    "root": {
        "type": "split",
        "direction": "right",
        "ratio": 0.25,
        "first": {"type": "pane", "pane_id": "w1:p1"},
        "second": {
            "type": "split",
            "direction": "down",
            "ratio": 0.8,
            "first": {"type": "pane", "pane_id": "w1:p2"},
            "second": {"type": "pane", "pane_id": "w1:p3"},
        },
    },
}


def handle(conn: socket.socket) -> None:
    with conn:
        data = b""
        while b"\n" not in data:
            chunk = conn.recv(65536)
            if not chunk:
                return
            data += chunk
        line = data.decode().strip()
        with open(log_path, "a", encoding="utf-8") as handle_log:
            handle_log.write(line + "\n")
        request = json.loads(line)
        method = request["method"]
        rid = request["id"]
        if method == "layout.export":
            response = {
                "id": rid,
                "result": {"type": "layout_export", "layout": layout},
            }
        elif method == "layout.set_split_ratio":
            response = {
                "id": rid,
                "result": {"type": "layout_split_ratio_set", "layout": layout},
            }
        else:
            response = {
                "id": rid,
                "error": {"code": "unknown_method", "message": method},
            }
        conn.sendall((json.dumps(response) + "\n").encode())


def serve() -> None:
    while True:
        conn, _ = server.accept()
        threading.Thread(target=handle, args=(conn,), daemon=True).start()


threading.Thread(target=serve, daemon=True).start()
# keep process alive
threading.Event().wait()
PY
server_pid=$!
trap 'kill "$server_pid" 2>/dev/null || true; rm -rf "$tmpdir"' EXIT

for _ in $(seq 1 50); do
  if [ -S "$socket" ]; then
    break
  fi
  sleep 0.05
done
if [ ! -S "$socket" ]; then
  printf 'not ok - stub socket did not appear\n' >&2
  exit 1
fi

HERDR_SOCKET_PATH="$socket" "$repo_root/target/release/herdr-balance-panes"

grep -Fq '"method":"layout.export"' "$log" || {
  printf 'not ok - expected layout.export\n' >&2
  cat "$log" >&2
  exit 1
}

# A | (B / C): two columns, so root rebalances to 0.5; nested rows to 0.5
python3 - "$log" <<'PY'
import json
import sys

log_path = sys.argv[1]
requests = [json.loads(line) for line in open(log_path, encoding="utf-8")]
assert requests[0]["method"] == "layout.export"
ratio_reqs = [req for req in requests if req["method"] == "layout.set_split_ratio"]
assert len(ratio_reqs) == 2, ratio_reqs
root = next(req for req in ratio_reqs if req["params"]["path"] == [])
nested = next(req for req in ratio_reqs if req["params"]["path"] == [True])
assert abs(root["params"]["ratio"] - 0.5) < 1e-5, root
assert abs(nested["params"]["ratio"] - 0.5) < 1e-5, nested
assert root["params"]["tab_id"] == "w1:t1"
print("ok - herdr-balance-panes")
PY
