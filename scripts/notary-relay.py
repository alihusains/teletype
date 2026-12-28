#!/usr/bin/env python3
"""Local CONNECT relay that sends its own outbound traffic over a chosen interface.

Why: on this host the default route is a slow VPN tunnel (ipsec0, ~30 KB/s),
but Wi-Fi (en0) reaches ~3 MB/s. notarytool aborts the 43 MB DMG upload with
HTTPClientError.deadlineExceeded when it goes through the tunnel.

This relay listens on 127.0.0.1 and, for every CONNECT, opens the outbound
socket bound to the en0 address. Point notarytool at it:

    HTTPS_PROXY=http://127.0.0.1:8899 HTTP_PROXY=http://127.0.0.1:8899 \
      ./scripts/notarize-macos.sh

The VPN stays on for all other traffic; only the notary traffic takes Wi-Fi.

Usage:
    scripts/notary-relay.py [--port 8899] [--bind-ip 192.168.0.127]
"""
from __future__ import annotations

import argparse
import selectors
import socket
import subprocess
import sys
import threading

BUF = 65536


def default_lan_ip() -> str:
    out = subprocess.run(
        ["ipconfig", "getifaddr", "en0"], capture_output=True, text=True
    )
    return out.stdout.strip()


def pipe(src: socket.socket, dst: socket.socket) -> None:
    try:
        while True:
            data = src.recv(BUF)
            if not data:
                break
            dst.sendall(data)
    except OSError:
        pass
    finally:
        for s in (src, dst):
            try:
                s.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass


def handle(client: socket.socket, bind_ip: str, bind_hosts: tuple[str, ...]) -> None:
    peer = ""
    try:
        client.settimeout(20)
        head = b""
        while b"\r\n\r\n" not in head:
            chunk = client.recv(BUF)
            if not chunk:
                return
            head += chunk
            if len(head) > 65536:
                return
        line = head.split(b"\r\n", 1)[0].decode("latin-1")
        parts = line.split()
        if len(parts) < 2 or parts[0].upper() != "CONNECT":
            client.sendall(b"HTTP/1.1 405 Method Not Allowed\r\n\r\n")
            return
        host, _, port_s = parts[1].rpartition(":")
        port = int(port_s or 443)
        peer = f"{host}:{port}"

        # Only the hosts named with --bind-hosts take the bound interface.
        # Everything else (the ASC API) keeps the normal route, because this
        # ISP blocks appstoreconnect.apple.com on the Wi-Fi path and the VPN
        # is the only way to reach it.
        use_bind = any(host == h or host.endswith("." + h) for h in bind_hosts)
        up = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        if use_bind:
            up.bind((bind_ip, 0))  # force the Wi-Fi source address
        up.settimeout(20)
        up.connect((socket.gethostbyname(host), port))
        up.settimeout(None)

        client.sendall(b"HTTP/1.1 200 Connection Established\r\n\r\n")
        client.settimeout(None)
        print(f"[relay] open {peer} via {bind_ip if use_bind else 'default route'}",
              flush=True)

        t = threading.Thread(target=pipe, args=(client, up), daemon=True)
        t.start()
        pipe(up, client)
        t.join(timeout=5)
    except Exception as exc:  # noqa: BLE001 - relay must not die on one socket
        print(f"[relay] error {peer or '?'}: {exc}", flush=True)
    finally:
        try:
            client.close()
        except OSError:
            pass


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", type=int, default=8899)
    ap.add_argument("--bind-ip", default="")
    ap.add_argument(
        "--bind-hosts",
        default="amazonaws.com,cloudfront.net",
        help="comma-separated suffixes whose traffic binds --bind-ip",
    )
    args = ap.parse_args()

    bind_hosts = tuple(h.strip() for h in args.bind_hosts.split(",") if h.strip())
    bind_ip = args.bind_ip or default_lan_ip()
    if not bind_ip:
        print("FAIL: en0 has no IPv4 address; pass --bind-ip", file=sys.stderr)
        return 1

    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("127.0.0.1", args.port))
    srv.listen(32)
    print(
        f"[relay] listening on 127.0.0.1:{args.port}; "
        f"{','.join(bind_hosts)} via {bind_ip}; all else on the default route",
        flush=True,
    )

    while True:
        conn, _ = srv.accept()
        threading.Thread(target=handle, args=(conn, bind_ip, bind_hosts), daemon=True).start()


if __name__ == "__main__":
    raise SystemExit(main())
