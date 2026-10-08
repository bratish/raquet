#!/usr/bin/env python3
"""Small local API server for validating Raquet importer packs."""

from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from urllib.parse import parse_qs, urlparse


class Handler(BaseHTTPRequestHandler):
    server_version = "RaquetTestbed/1.0"

    def do_GET(self):
        parsed = urlparse(self.path)
        if parsed.path == "/health":
            self.json({"ok": True})
        elif parsed.path == "/users":
            self.json(
                {
                    "users": [{"id": "u_1", "name": "Ada"}],
                    "query": parse_qs(parsed.query),
                    "authorization": self.headers.get("Authorization"),
                    "cookie": self.headers.get("Cookie"),
                }
            )
        else:
            self.not_found()

    def do_POST(self):
        parsed = urlparse(self.path)
        body = self.read_body()
        content_type = self.headers.get("Content-Type", "")
        if parsed.path == "/users":
            self.json({"received": self.decode_json(body), "content_type": content_type})
        elif parsed.path == "/login":
            self.json({"form": parse_qs(body.decode("utf-8")), "content_type": content_type})
        elif parsed.path == "/graphql":
            self.json({"graphql": self.decode_json(body), "content_type": content_type})
        elif parsed.path == "/upload":
            self.json({"multipart": "multipart/form-data" in content_type, "bytes": len(body)})
        else:
            self.not_found()

    def read_body(self):
        length = int(self.headers.get("Content-Length", "0"))
        return self.rfile.read(length)

    def decode_json(self, body):
        try:
            return json.loads(body.decode("utf-8"))
        except Exception:
            return None

    def json(self, payload, status=200):
        data = json.dumps(payload).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def not_found(self):
        self.json({"error": "not found"}, 404)

    def log_message(self, fmt, *args):
        return


if __name__ == "__main__":
    server = ThreadingHTTPServer(("127.0.0.1", 8765), Handler)
    print("Raquet testbed API listening on http://127.0.0.1:8765")
    server.serve_forever()
