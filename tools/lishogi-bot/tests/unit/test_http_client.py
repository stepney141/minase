"""Unit tests for http_client.py pure policy decisions and loopback NDJSON streaming."""

from __future__ import annotations

import json
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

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
    def test_ndjson_chunk_splitting_heartbeats_post_endpoints_and_token_redaction(self) -> None:
        secret = "lip_unit_secret_xyz"
        received_auth: list[str] = []
        received_paths: list[tuple[str, str]] = []
        slow_release = threading.Event()

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, format: str, *args: object) -> None:  # noqa: A002
                del format, args

            def do_GET(self) -> None:  # noqa: N802
                received_auth.append(self.headers.get("Authorization", ""))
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
                elif self.path == "/api/stream/stall":
                    self.send_response(200)
                    self.end_headers()
                    self.wfile.flush()
                    slow_release.wait(timeout=2.0)
                elif self.path == "/api/fail401":
                    body = f"invalid token {secret}".encode("utf-8")
                    self.send_response(401)
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)

            def do_POST(self) -> None:  # noqa: N802
                length = int(self.headers.get("Content-Length", "0"))
                raw = self.rfile.read(length).decode("utf-8")
                received_paths.append((self.path, raw))
                if "/429/" in self.path:
                    self.send_response(429)
                    self.send_header("Retry-After", "7")
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    return
                if "/404/" in self.path:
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

        server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        port = server.server_address[1]
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            client = LishogiHttpClient(
                f"http://127.0.0.1:{port}/",
                secret,
                connect_timeout=1.0,
                read_timeout=0.15,
            )
            acc = client.get_account()
            self.assertEqual(acc["id"], "minase-bot")
            self.assertEqual(received_auth[0], f"Bearer {secret}")

            items = list(client.iter_ndjson_stream("/api/stream/event"))
            self.assertEqual(
                items,
                [
                    {"type": "ping"},
                    None,
                    None,
                    {"type": "gameFinish", "game": {"id": "g1"}},
                ],
            )

            # Read timeout detection on stalled stream:
            with self.assertRaises(HttpClientError) as ctx_timeout:
                list(client.iter_ndjson_stream("/api/stream/stall"))
            self.assertNotIn(secret, str(ctx_timeout.exception))
            slow_release.set()

            # 401 exception redacts token even when server echoes token in response body:
            with self.assertRaises(HttpClientError) as ctx_auth:
                client.get_json("/api/fail401")
            self.assertNotIn(secret, str(ctx_auth.exception))

            # Game POST actions & single-attempt non-retrying return values:
            self.assertEqual(
                client.post_game_action("g1", PostKind.MOVE, move="8i8h"),
                (PostStatus.OK, None),
            )
            self.assertEqual(
                client.post_game_action("g1", PostKind.CHAT, chat_text="Hello!"),
                (PostStatus.OK, None),
            )
            self.assertEqual(
                client.post_game_action("404", PostKind.RESIGN),
                (PostStatus.NOT_FOUND_404, None),
            )
            self.assertEqual(
                client.post_game_action("429", PostKind.ABORT),
                (PostStatus.RETRYABLE_ERROR, 7_000),
            )
            # Single-attempt verification: each post_game_action sent exactly 1 POST request without hidden retries:
            self.assertEqual(len(received_paths), 4)
            self.assertIn(("/api/bot/game/g1/move/8i8h", ""), received_paths)
            self.assertTrue(client.accept_challenge("ch_ok"))
            self.assertFalse(client.accept_challenge("404"))
            with self.assertRaises(HttpClientError) as ctx_ch429:
                client.accept_challenge("429")
            self.assertEqual(ctx_ch429.exception.status_code, 429)
        finally:
            slow_release.set()
            server.shutdown()
            server.server_close()
            thread.join(timeout=2.0)


if __name__ == "__main__":
    unittest.main()
