"""Unit tests for http_client.py pure policy decisions and loopback NDJSON streaming."""

from __future__ import annotations

import json
import queue
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs

from lishogi_bot.http_client import (
    HttpClientError,
    LishogiHttpClient,
    classify_post_status,
    compute_backoff_seconds,
    parse_retry_after_seconds,
    redact_secrets,
)
from lishogi_bot.session import PostKind, PostStatus


class TestHttpPolicyPure(unittest.TestCase):
    def test_exponential_backoff_and_cap_at_60_seconds(self) -> None:
        self.assertEqual(compute_backoff_seconds(0), 1.0)
        self.assertEqual(compute_backoff_seconds(1), 2.0)
        self.assertEqual(compute_backoff_seconds(2), 4.0)
        self.assertEqual(compute_backoff_seconds(5), 32.0)
        self.assertEqual(compute_backoff_seconds(6), 60.0)
        self.assertEqual(compute_backoff_seconds(12), 60.0)

    def test_retry_after_header_parsing(self) -> None:
        self.assertEqual(parse_retry_after_seconds("15"), 15.0)
        self.assertEqual(parse_retry_after_seconds("120"), 120.0)
        self.assertEqual(parse_retry_after_seconds("2.5"), 2.5)
        for invalid in (None, "", "0", "-5", "Wed, 21 Oct 2026 07:28:00 GMT", "abc"):
            with self.subTest(invalid=invalid):
                self.assertEqual(parse_retry_after_seconds(invalid), 60.0)

    def test_post_status_classification(self) -> None:
        self.assertEqual(classify_post_status(200), (PostStatus.OK, None))
        self.assertEqual(classify_post_status(204), (PostStatus.OK, None))
        self.assertEqual(classify_post_status(404), (PostStatus.NOT_FOUND_404, None))
        self.assertEqual(
            classify_post_status(429, "12"),
            (PostStatus.RETRYABLE_ERROR, 12_000),
        )
        self.assertEqual(
            classify_post_status(429, None),
            (PostStatus.RETRYABLE_ERROR, 60_000),
        )
        self.assertEqual(classify_post_status(500), (PostStatus.RETRYABLE_ERROR, None))
        self.assertEqual(classify_post_status(503), (PostStatus.RETRYABLE_ERROR, None))
        self.assertEqual(classify_post_status(400), (PostStatus.CLIENT_ERROR_4XX, None))
        self.assertEqual(classify_post_status(401), (PostStatus.CLIENT_ERROR_4XX, None))
        self.assertEqual(classify_post_status(403), (PostStatus.CLIENT_ERROR_4XX, None))

    def test_redact_secrets_strips_token_and_bearer_header(self) -> None:
        secret = "lip_super_secret_token_999"
        msg = f"GET failed with Authorization: Bearer {secret} (raw={secret})"
        redacted = redact_secrets(msg, secret)
        self.assertNotIn(secret, redacted)
        self.assertIn("<redacted>", redacted)


class TestHttpClientLoopback(unittest.TestCase):
    def start_server(self, handler: type[BaseHTTPRequestHandler]) -> str:
        server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
        thread = threading.Thread(target=server.serve_forever)
        self.addCleanup(server.server_close)
        self.addCleanup(thread.join)
        self.addCleanup(server.shutdown)
        thread.start()
        return f"http://127.0.0.1:{server.server_address[1]}/"

    def test_ndjson_heartbeats_and_http_action_requests_match_api_contract(self) -> None:
        secret = "lip_unit_secret_xyz"
        requests: list[tuple[str, str, str | None, bytes | dict[str, list[str]]]] = []

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, format: str, *args: object) -> None:  # noqa: A002
                del format, args

            def do_GET(self) -> None:  # noqa: N802
                requests.append(("GET", self.path, self.headers.get("Authorization"), b""))
                if self.path == "/api/account":
                    body = json.dumps({"id": "minase-bot", "username": "minase-bot"}).encode("utf-8")
                    self.send_response(200)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)
                elif self.path == "/api/stream/event":
                    self.send_response(200)
                    self.send_header("Content-Type", "application/x-ndjson")
                    self.end_headers()
                    # Split first JSON across two writes, emit blank heartbeat lines, then second JSON!
                    part1 = b'{"type":"p'
                    part2 = b'ing"}\n\n   \n{"type":"gameFinish","game":{"id":"g1"}}\n'
                    self.wfile.write(part1)
                    self.wfile.flush()
                    self.wfile.write(part2)
                    self.wfile.flush()
                elif self.path == "/api/fail401":
                    body = f"invalid token {secret}".encode("utf-8")
                    self.send_response(401)
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)

            def do_POST(self) -> None:  # noqa: N802
                length = int(self.headers.get("Content-Length", "0"))
                raw = self.rfile.read(length)
                payload = (
                    parse_qs(raw.decode("utf-8"), keep_blank_values=True, strict_parsing=True)
                    if self.path.endswith(("/chat", "/decline")) else raw
                )
                requests.append(("POST", self.path, self.headers.get("Authorization"), payload))
                if self.path.startswith(("/api/bot/game/429/", "/api/challenge/429/")):
                    self.send_response(429)
                    self.send_header("Retry-After", "7")
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    return
                if self.path.startswith(("/api/bot/game/404/", "/api/challenge/404/")):
                    self.send_response(404)
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    return
                body = b'{"ok":true}'
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

        client = LishogiHttpClient(self.start_server(Handler), secret)
        self.assertEqual(client.get_account()["id"], "minase-bot")
        self.assertEqual(
            list(client.iter_ndjson_stream("/api/stream/event")),
            [{"type": "ping"}, None, None, {"type": "gameFinish", "game": {"id": "g1"}}],
        )
        with self.assertRaises(HttpClientError) as ctx_auth:
            client.get_json("/api/fail401")
        self.assertEqual(ctx_auth.exception.status_code, 401)
        self.assertNotIn(secret, str(ctx_auth.exception))

        self.assertEqual(client.post_game_action("g1", PostKind.MOVE, move="8i8h"), (PostStatus.OK, None))
        self.assertEqual(client.post_game_action("g1", PostKind.CHAT, chat_text="Hello + 世界"), (PostStatus.OK, None))
        self.assertEqual(client.post_game_action("404", PostKind.RESIGN), (PostStatus.NOT_FOUND_404, None))
        self.assertEqual(client.post_game_action("429", PostKind.ABORT), (PostStatus.RETRYABLE_ERROR, 7_000))
        self.assertTrue(client.accept_challenge("ch_ok"))
        self.assertTrue(client.decline_challenge("ch_no", "later"))
        self.assertFalse(client.accept_challenge("404"))
        with self.assertRaises(HttpClientError) as ctx_ch429:
            client.accept_challenge("429")
        self.assertEqual(ctx_ch429.exception.status_code, 429)

        auth = f"Bearer {secret}"
        self.assertEqual(requests, [
            ("GET", "/api/account", auth, b""),
            ("GET", "/api/stream/event", auth, b""),
            ("GET", "/api/fail401", auth, b""),
            ("POST", "/api/bot/game/g1/move/8i8h", auth, b""),
            ("POST", "/api/bot/game/g1/chat", auth, {"room": ["player"], "text": ["Hello + 世界"]}),
            ("POST", "/api/bot/game/404/resign", auth, b""),
            ("POST", "/api/bot/game/429/abort", auth, b""),
            ("POST", "/api/challenge/ch_ok/accept", auth, b""),
            ("POST", "/api/challenge/ch_no/decline", auth, {"reason": ["later"]}),
            ("POST", "/api/challenge/404/accept", auth, b""),
            ("POST", "/api/challenge/429/accept", auth, b""),
        ])

    def test_stream_read_timeout_after_headers_on_stalled_body(self) -> None:
        secret = "lip_unit_secret_xyz"
        headers_received = threading.Event()
        release_body = threading.Event()
        results: queue.Queue[Exception | None] = queue.Queue()

        class StallHandler(BaseHTTPRequestHandler):
            def log_message(self, format: str, *args: object) -> None:  # noqa: A002
                del format, args

            def do_GET(self) -> None:  # noqa: N802
                self.send_response(200)
                self.end_headers()
                self.wfile.flush()
                release_body.wait()

        client = LishogiHttpClient(self.start_server(StallHandler), secret, connect_timeout=10, read_timeout=0.15)

        def read_stream():
            try:
                list(client.iter_ndjson_stream("/api/stream/stall", on_connected=headers_received.set))
            except Exception as error:
                results.put(error)
            else:
                results.put(None)

        reader = threading.Thread(target=read_stream)
        reader.start()
        try:
            self.assertTrue(headers_received.wait(timeout=3), "response headers not received")
            try:
                error = results.get(timeout=3)
            except queue.Empty:
                self.fail("read did not time out while the server held the response body")
            self.assertIsInstance(error, HttpClientError)
            self.assertNotIn(secret, str(error))
        finally:
            release_body.set()
            reader.join()


if __name__ == "__main__":
    unittest.main()
