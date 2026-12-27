"""The echo example's server: sends every WebSocket message straight back.

Run it with `python3 server.py`. It uses only Python's standard library and
takes connections from this computer only. It does just enough of the
protocol for the example; build a real game's server on a WebSocket library.
"""

import base64
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = 8080
MAX_LENGTH = 1 << 20  # the longest message it takes, in bytes
CLOSE, PING, PONG = 0x8, 0x9, 0xA


class Echo(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        """Turns the HTTP request into a WebSocket connection (RFC 6455)."""
        self.close_connection = True
        # Any web page may connect. A real server checks the Origin header.
        key = self.headers.get("Sec-WebSocket-Key")
        if key is None:
            self.send_error(426, "This is a WebSocket server")
            return
        digest = hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode())
        self.send_response(101)
        self.send_header("Upgrade", "websocket")
        self.send_header("Connection", "Upgrade")
        self.send_header("Sec-WebSocket-Accept", base64.b64encode(digest.digest()).decode())
        self.end_headers()
        try:
            while self.echo_frame():
                pass
        except (ConnectionError, EOFError):
            pass
        self.log_message("disconnected")

    def echo_frame(self):
        """Sends one frame back. Returns False once the client has closed."""
        first, length = self.read(2)
        length &= 0x7F  # the top bit says the data is masked: a client's always is
        if length == 126:
            length = int.from_bytes(self.read(2), "big")
        elif length == 127:
            length = int.from_bytes(self.read(8), "big")
        if length > MAX_LENGTH:
            # A close with 1009, "message too big".
            self.wfile.write(bytes([0x80 | CLOSE, 2]) + (1009).to_bytes(2, "big"))
            return False
        mask = self.read(4)
        data = bytes(b ^ mask[i % 4] for i, b in enumerate(self.read(length)))

        kind = first & 0x0F
        if kind == PING:
            first = first & 0xF0 | PONG
        # A server's frames are the same, but not masked.
        if length < 126:
            header = bytes([first, length])
        elif length < 1 << 16:
            header = bytes([first, 126]) + length.to_bytes(2, "big")
        else:
            header = bytes([first, 127]) + length.to_bytes(8, "big")
        self.wfile.write(header + data)
        return kind != CLOSE

    def read(self, count):
        data = self.rfile.read(count)
        if len(data) < count:
            raise EOFError
        return data


print(f"Echo server on ws://127.0.0.1:{PORT} (Ctrl+C stops it)")
try:
    ThreadingHTTPServer(("127.0.0.1", PORT), Echo).serve_forever()
except KeyboardInterrupt:
    pass
