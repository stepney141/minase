"""HTTP/HTTPS transport, NDJSON line reader, backoff policy, and token redaction for the Lishogi Bot API.

Uses http.client with 10s connect and 30s read timeouts, reconstructs newline-delimited JSON across
arbitrary chunk boundaries while emitting None for blank heartbeat lines, classifies single-attempt
POST responses without internal retries, computes 1s..60s exponential backoff and HTTP 429 Retry-After
delays, and strips LISHOGI_BOT_TOKEN and Authorization headers from all exceptions and logs.
"""

from __future__ import annotations

import http.client
import json
import math
import socket
import threading
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from urllib.parse import quote, urlencode, urlsplit

from lishogi_bot.session import PostKind, PostStatus

CONNECT_TIMEOUT_SECONDS = 10.0
READ_TIMEOUT_SECONDS = 30.0
BACKOFF_INITIAL_SECONDS = 1.0
BACKOFF_MAX_SECONDS = 60.0
DEFAULT_RETRY_AFTER_SECONDS = 60.0


class HttpClientError(RuntimeError):
    def __init__(self, message, *, status_code=None, retry_after_seconds=None):
        super().__init__(message)
        self.status_code = status_code
        self.retry_after_seconds = retry_after_seconds


def compute_backoff_seconds(attempt: int) -> float:
    return min(BACKOFF_MAX_SECONDS, float(2 ** min(6, max(0, attempt))))


def parse_retry_after_seconds(header_value: str | None) -> float:
    try:
        seconds = float(header_value)
    except (ValueError, TypeError):
        return DEFAULT_RETRY_AFTER_SECONDS
    return seconds if math.isfinite(seconds) and seconds > 0 else DEFAULT_RETRY_AFTER_SECONDS


def redact_secrets(text: str, token: str) -> str:
    return text.replace(f"Bearer {token}", "<redacted>").replace(token, "<redacted>") if token else text


def classify_post_status(
    status_code: int,
    retry_after_header: str | None = None,
) -> tuple[PostStatus, int | None]:
    if 200 <= status_code <= 299:
        return PostStatus.OK, None
    if status_code == 404:
        return PostStatus.NOT_FOUND_404, None
    if status_code == 429:
        seconds = parse_retry_after_seconds(retry_after_header)
        whole = int(seconds)
        milliseconds = seconds * 1000
        return PostStatus.RETRYABLE_ERROR, (
            round(milliseconds) if math.isfinite(milliseconds)
            else whole * 1000 + round((seconds - whole) * 1000)
        )
    if 500 <= status_code <= 599:
        return PostStatus.RETRYABLE_ERROR, None
    return PostStatus.CLIENT_ERROR_4XX, None


class _StreamStop(threading.Event):
    """Interrupt a stream read when its owner retires the connection."""

    def __init__(self):
        super().__init__()
        self._lock = threading.Lock()
        self._socket = None

    def bind(self, sock):
        with self._lock:
            self._socket = sock
            if self.is_set():
                self._interrupt()

    def _interrupt(self):
        if self._socket is not None:
            try:
                self._socket.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass

    def set(self):
        with self._lock:
            super().set()
            self._interrupt()


class LishogiHttpClient:
    def __init__(
        self,
        base_url: str,
        token: str,
        *,
        connect_timeout: float = CONNECT_TIMEOUT_SECONDS,
        read_timeout: float = READ_TIMEOUT_SECONDS,
    ) -> None:
        try:
            url = urlsplit(base_url)
            if url.scheme not in ("http", "https") or not url.hostname or url.username is not None:
                raise ValueError("Expected an HTTP(S) base URL without credentials")
            self._host, self._port = url.hostname, url.port
        except ValueError as exc:
            raise HttpClientError(redact_secrets(str(exc), token)) from None
        self._connection_type = (
            http.client.HTTPSConnection if url.scheme == "https" else http.client.HTTPConnection
        )
        self._prefix = url.path.rstrip("/")
        self._token = token
        self._connect_timeout = connect_timeout
        self._read_timeout = read_timeout
        self._post_response = threading.local()

    @contextmanager
    def _response(self, method, path, form=None, stop_event=None):
        connection = self._connection_type(self._host, self._port, timeout=self._connect_timeout)
        interrupt = stop_event if isinstance(stop_event, _StreamStop) else None
        headers = {"Authorization": f"Bearer {self._token}"}
        body = None
        if form is not None:
            body = urlencode(form)
            headers["Content-Type"] = "application/x-www-form-urlencoded"
        try:
            connection.connect()
            sock = connection.sock
            sock.settimeout(self._read_timeout)
            if interrupt is not None:
                interrupt.bind(sock)
            connection.request(method, self._prefix + path, body=body, headers=headers)
            with connection.getresponse() as response:
                yield response
        except (OSError, http.client.HTTPException, ValueError) as exc:
            raise HttpClientError(redact_secrets(str(exc), self._token)) from None
        finally:
            if interrupt is not None:
                interrupt.bind(None)
            connection.close()

    def _require_status(self, response, success):
        if response.status not in success:
            retry = (
                parse_retry_after_seconds(response.getheader("Retry-After"))
                if response.status == 429 else None
            )
            raise HttpClientError(
                redact_secrets(f"HTTP {response.status}", self._token),
                status_code=response.status, retry_after_seconds=retry,
            )

    @staticmethod
    def _object(data):
        result = json.loads(data)
        if not isinstance(result, dict):
            raise ValueError("Expected a JSON object")
        return result

    def get_json(self, path: str) -> dict[str, object]:
        with self._response("GET", path) as response:
            self._require_status(response, range(200, 300))
            return self._object(response.read())

    def get_account(self) -> dict[str, object]:
        return self.get_json("/api/account")

    def accept_challenge(self, challenge_id: str) -> bool:
        return self._challenge_post(challenge_id, "accept")

    def decline_challenge(self, challenge_id: str, reason: str) -> bool:
        return self._challenge_post(challenge_id, "decline", {"reason": reason})

    def _challenge_post(self, challenge_id, action, form=None):
        with self._response(
            "POST",
            f"/api/challenge/{quote(challenge_id, safe='')}/{action}",
            form,
            stop_event=getattr(self._post_response, "stop", None),
        ) as response:
            if response.status == 404:
                return False
            self._require_status(response, range(200, 300))
            return True

    def post_game_action(
        self,
        game_id: str,
        kind: PostKind,
        *,
        move: str | None = None,
        chat_text: str | None = None,
    ) -> tuple[PostStatus, int | None]:
        path = f"/api/bot/game/{quote(game_id, safe='')}/{kind.value}"
        form = None
        if kind is PostKind.MOVE:
            if move is None:
                raise ValueError("Move POST requires a move")
            path += "/" + quote(move, safe="")
        elif kind is PostKind.CHAT:
            if chat_text is None:
                raise ValueError("Chat POST requires text")
            form = {"room": "player", "text": chat_text}
        try:
            with self._response(
                "POST", path, form, stop_event=getattr(self._post_response, "stop", None),
            ) as response:
                self._post_response.status = response.status
                return classify_post_status(response.status, response.getheader("Retry-After"))
        except HttpClientError:
            return PostStatus.RETRYABLE_ERROR, None

    def iter_ndjson_stream(
        self,
        path: str,
        *,
        stop_event: threading.Event | None = None,
        on_connected: Callable[[], None] | None = None,
    ) -> Iterator[dict[str, object] | None]:
        if stop_event is not None and stop_event.is_set():
            return
        with self._response("GET", path, stop_event=stop_event) as response:
            self._require_status(response, (200,))
            if on_connected is not None:
                on_connected()
            while stop_event is None or not stop_event.is_set():
                line = response.readline()
                if not line or (stop_event is not None and stop_event.is_set()):
                    return
                yield self._object(line) if line.strip() else None
