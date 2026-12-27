"""Non-blocking event-queue drivers for Coordinator, per-game GameSession workers, and offline --self-check.

Runs HTTP stream readers and single-attempt POSTs on helper threads while owning Coordinator and
GameSession state exclusively on single monotonic-clock event-queue loops, writes token-redacted
global (<log_dir>/lishogi-bot.log) and per-game (<log_dir>/games/<game_id>.log) audit logs, and
executes token-free offline --self-check verifying network_sha256, search, ponder stop, and reaping.
"""

from __future__ import annotations

import queue
import re
import signal
import sys
import threading
import time
from contextlib import contextmanager
from datetime import datetime, timezone
from pathlib import Path
from urllib.parse import quote

from lishogi_bot import session as game
from lishogi_bot.config import BotConfig
from lishogi_bot.coordinator import (
    AcceptChallengeAction, Coordinator, DeclineChallengeAction, SpawnWorkerAction,
    WorkerLaunchMode, WorkerOutcome,
)
from lishogi_bot.http_client import (
    HttpClientError, LishogiHttpClient, _StreamStop, compute_backoff_seconds, redact_secrets,
)
from lishogi_bot.types import (
    AccountInfo, ChallengeCanceledEvent, ChallengeEvent, GameFinishEvent, GameFullEvent,
    GameStartEvent, GameStateEvent, parse_account, parse_game_stream_event, parse_stream_event,
)
from lishogi_bot.usi_process import UsiLineEvent, UsiProcess


def _now():
    return time.monotonic_ns() // 1_000_000


def _receive(inbox, *deadlines):
    deadline = min((d for d in deadlines if d is not None), default=None)
    timeout = None if deadline is None else min(
        threading.TIMEOUT_MAX, max(0, deadline - _now()) / 1000
    )
    try:
        return inbox.get(timeout=timeout)
    except queue.Empty:
        return ("tick",)


def _retry_ms(seconds):
    whole = int(seconds)
    return whole * 1000 + round((seconds - whole) * 1000)


@contextmanager
def _log_file(path, token=""):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as output:
        def log(message):
            timestamp = datetime.now(timezone.utc).isoformat()
            print(redact_secrets(f"{timestamp} monotonic_ms={_now()} {message}", token),
                  file=output, flush=True)
        yield log


def _start(target, *args):
    thread = threading.Thread(target=target, args=args, daemon=True)
    thread.start()
    return thread


class _Stream:
    def __init__(self, client, path, inbox):
        self.client = client
        self.path = path
        self.inbox = inbox
        self.connection_id = 0
        self.attempt = 0
        self.deadline = _now()
        self.stop = None
        self.readers = []

    def retire(self):
        if self.stop is not None:
            self.stop.set()
            self.stop = None

    def open(self):
        self.retire()
        self.deadline = None
        self.connection_id += 1
        self.stop = _StreamStop()
        self.readers = [reader for reader in self.readers if reader.is_alive()]
        self.readers.append(_start(self._read, self.connection_id, self.stop))

    def _read(self, generation, stop):
        def emit(kind, payload=None):
            if not stop.is_set():
                self.inbox.put((kind, generation, payload, _now()))

        error = None
        try:
            for data in self.client.iter_ndjson_stream(
                self.path, stop_event=stop, on_connected=lambda: emit("connected"),
            ):
                emit("stream", data)
        except Exception as exc:
            error = exc
        finally:
            emit("disconnected", error)

    def retry_delay(self, error):
        delay = compute_backoff_seconds(self.attempt)
        self.attempt += 1
        if isinstance(error, HttpClientError) and error.retry_after_seconds is not None:
            return _retry_ms(error.retry_after_seconds)
        return round(delay * 1000)

    def close(self):
        self.retire()
        for reader in self.readers:
            reader.join(timeout=2.0)


def run_game_worker(
    *,
    config: BotConfig,
    bot_account: AccountInfo,
    game_id: str,
    launch_mode: WorkerLaunchMode,
    http_client: LishogiHttpClient,
    log_dir: Path,
    on_progress=None,
    search_watchdog_grace_ms: int = 15_000,
) -> WorkerOutcome:
    return _run_game(
        config, bot_account, game_id, launch_mode, http_client, log_dir,
        on_progress, search_watchdog_grace_ms, queue.Queue(),
    )


def _run_game(config, account, game_id, mode, client, log_dir, on_progress, grace, inbox):
    token = getattr(client, "_token", "")
    safe_id = quote(redact_secrets(game_id, token), safe="")
    with _log_file(log_dir / "games" / f"{safe_id}.log", token) as log:
        session = game.GameSession(config, account, game_id, mode, search_watchdog_grace_ms=grace)
        stream = _Stream(client, f"/api/bot/game/stream/{quote(game_id, safe='')}", inbox)
        timers = {}
        engine = None
        engine_id = 0
        position = None
        search_info = {}
        posts = []
        finished = False

        def post(action, stop):
            sent = _now()
            status_code = None
            error = None
            transport = getattr(client, "_post_response", None)
            if transport is not None:
                transport.stop = stop
            try:
                status, retry = client.post_game_action(
                    game_id, action.kind, move=action.move, chat_text=action.chat_text,
                )
                status_code = getattr(transport, "status", None)
            except Exception as exc:
                status, retry, error = game.PostStatus.RETRYABLE_ERROR, None, exc
            inbox.put(("post", action, sent, _now(), status, retry, status_code, error))

        try:
            while True:
                now = _now()
                timer = min(timers.values(), key=lambda t: t.deadline_ms, default=None)
                if timer is not None and timer.deadline_ms <= now:
                    del timers[timer.timer_id]
                    actions = session.on_timer_expired(timer.timer_id, now)
                elif stream.deadline is not None and stream.deadline <= now:
                    stream.open()
                    continue
                else:
                    kind, *payload = _receive(
                        inbox, stream.deadline, None if timer is None else timer.deadline_ms,
                    )
                    now = _now()
                    if kind == "shutdown":
                        return WorkerOutcome.WORKER_FAULT
                    if kind == "tick":
                        continue
                    if kind == "post":
                        action, sent, received, status, retry, code, error = payload
                        log(f"POST {action.kind.value} attempt={action.attempt} request_id={action.request_id} "
                            f"sent_ms={sent} received_ms={received} HTTP={code} status={status.value} error={error}")
                        actions = session.on_post_result(action.request_id, status, now, retry_after_ms=retry)
                    elif kind == "usi":
                        generation, event = payload
                        if generation != engine_id or engine is None:
                            continue
                        if isinstance(event, UsiLineEvent):
                            log(f"connection_id={stream.connection_id} search_id={event.search_id} USI < {event.line}")
                            if event.line.startswith("info depth ") and " score " in event.line:
                                search_info[event.search_id] = event.line
                            if event.line.startswith("bestmove"):
                                log(f"search_id={event.search_id} last_search_info={search_info.pop(event.search_id, None)}")
                            actions = session.on_usi_line(event.line, now, search_id=event.search_id)
                        else:
                            actions = session.on_engine_terminated(event.returncode, now)
                    else:
                        generation, data, received = payload
                        if generation != stream.connection_id or stream.stop is None:
                            continue
                        if kind == "connected":
                            log(f"connection_id={generation} connected")
                            actions = session.on_stream_connected(generation, now)
                        elif kind == "disconnected":
                            log(f"connection_id={generation} disconnected error={data}")
                            if isinstance(data, HttpClientError) and data.status_code == 404:
                                stream.retire()
                                actions = session.on_stream_game_not_found(now)
                            else:
                                if (isinstance(data, HttpClientError) and data.status_code is not None
                                        and 400 <= data.status_code < 500 and data.status_code != 429):
                                    return WorkerOutcome.WORKER_FAULT
                                delay = stream.retry_delay(data)
                                actions = session.on_stream_disconnected(generation, now, retry_delay_ms=delay)
                                stream.retire()
                                if not actions and session.engine_phase is game.EnginePhase.UNSTARTED:
                                    stream.deadline = now + delay
                                elif not actions and not any(
                                    t.kind is game.TimerKind.RECONNECT_WAIT for t in timers.values()
                                ):
                                    # Failure before HTTP 200 on a reconnect.
                                    stream.deadline = now + delay
                        else:
                            event = None if data is None else parse_game_stream_event(data, account.user_id)
                            if event is None:
                                continue
                            stream.attempt = 0
                            if isinstance(event, GameFullEvent):
                                position = event.initial_position
                            state = event.state if isinstance(event, GameFullEvent) else event
                            if isinstance(state, GameStateEvent) and position is not None:
                                ply = len(state.moves)
                                log(f"connection_id={generation} event={data['type']} ply={ply} "
                                    f"turn={position.turn_at_ply(ply).value} btime={state.btime_ms} "
                                    f"wtime={state.wtime_ms} binc={state.binc_ms} winc={state.winc_ms} "
                                    f"byo={state.byo_ms} status={state.status}")
                            submission = session._submission
                            reconcile = (
                                isinstance(event, GameFullEvent) and submission is not None
                                and submission.state is game.SubmissionState.UNCERTAIN
                            )
                            actions = session.on_stream_event(generation, event, received, now_ms=now)
                            if isinstance(state, GameStateEvent) and hasattr(session, "_clock"):
                                clock = session._clock
                                log(f"connection_id={generation} clock_phase={clock.byoyomi_phase.value} "
                                    f"p_stop={clock.confirmed_main_stop_ply} elapsed_ms={max(0, now - received)}")
                            if reconcile:
                                log(f"connection_id={generation} reconciliation={submission.state.value} actions={actions!r}")

                for action in actions:
                    if isinstance(action, game.StartEngineAction):
                        engine_id += 1
                        engine = UsiProcess(
                            config.engine.path,
                            lambda event, generation=engine_id: inbox.put(("usi", generation, event)),
                        )
                        search_info.clear()
                    elif isinstance(action, game.SendUsiAction):
                        log(f"connection_id={stream.connection_id} search_id={action.search_id} USI > {action.command}")
                        if action.command != "quit":
                            engine.send_line(action.command, search_id=action.search_id)
                    elif isinstance(action, game.CloseEngineAction):
                        engine.close(force=action.force)
                        engine = None
                    elif isinstance(action, game.SendPostAction):
                        log(f"POST {action.kind.value} attempt={action.attempt} request_id={action.request_id} queued")
                        posts = [(thread, stop) for thread, stop in posts if thread.is_alive()]
                        stop = _StreamStop()
                        posts.append((_start(post, action, stop), stop))
                    elif isinstance(action, game.SetTimerAction):
                        timers[action.timer_id] = action
                        if action.kind is game.TimerKind.RECONNECT_WAIT:
                            stream.retire()
                            stream.deadline = None
                    elif isinstance(action, game.CancelTimerAction):
                        timers.pop(action.timer_id, None)
                    elif isinstance(action, game.ReconnectStreamAction):
                        stream.retire()
                        stream.deadline = now + action.delay_ms
                    elif isinstance(action, game.NotifyProgressAction):
                        log(f"progress ply={action.ply}")
                        if on_progress is not None:
                            on_progress()
                    elif isinstance(action, game.FinishSessionAction):
                        log(f"finish outcome={action.outcome.value} reason={action.reason}")
                        finished = action.outcome is WorkerOutcome.GAME_FINISHED
                        return action.outcome
        except Exception as exc:
            log(f"Worker error: {exc}")
            return WorkerOutcome.WORKER_FAULT
        finally:
            stream.retire()
            # A completed game can still have a farewell POST in flight.
            if not finished:
                for _, stop in posts:
                    stop.set()
            if engine is not None:
                engine.close(force=not finished)
            stream.close()
            if isinstance(client, LishogiHttpClient):
                # Bound the time spent delivering the farewell before interrupting reads.
                deadline = _now() + 5_000 if finished else _now()
                for thread, stop in posts:
                    thread.join(timeout=max(0, deadline - _now()) / 1000)
                    if thread.is_alive():
                        stop.set()
                        thread.join(timeout=2.0)
            while True:
                try:
                    event = inbox.get_nowait()
                except queue.Empty:
                    break
                if event[0] == "post":
                    _, action, sent, received, status, _, code, error = event
                    log(f"POST {action.kind.value} attempt={action.attempt} request_id={action.request_id} "
                        f"sent_ms={sent} received_ms={received} HTTP={code} status={status.value} error={error}")


def run_bot(*, config: BotConfig, token: str, log_dir: Path) -> int:
    try:
        with _log_file(log_dir / "lishogi-bot.log", token) as log:
            return _run_bot(config, token, log_dir, log)
    except Exception as exc:
        print(redact_secrets(str(exc), token), file=sys.stderr)
        return 1


def _run_bot(config, token, log_dir, log):
    inbox = queue.Queue()
    client = LishogiHttpClient(config.url, token)
    stream = _Stream(client, "/api/stream/event", inbox)
    workers = {}
    challenge_threads = []
    challenge_wait = None
    deferred_challenge_events = []
    pending_challenges = []
    handlers = {}
    stopping = threading.Event()

    def shutdown(signum, frame):
        stopping.set()
        inbox.put(("shutdown",))

    def worker(action, events):
        game_id = action.game_id
        outcome = WorkerOutcome.WORKER_FAULT
        try:
            outcome = _run_game(
                config, account, game_id, action.mode, client, log_dir,
                lambda: inbox.put(("progress", game_id)), 15_000, events,
            )
        except Exception as exc:
            inbox.put(("worker_error", exc))
        finally:
            inbox.put(("exit", game_id, outcome))

    def challenge(action, stop):
        accepted = isinstance(action, AcceptChallengeAction)
        error = None
        transport = getattr(client, "_post_response", None)
        if transport is not None:
            transport.stop = stop
        try:
            success = (
                client.accept_challenge(action.challenge_id) if accepted
                else client.decline_challenge(action.challenge_id, action.reason)
            )
        except Exception as exc:
            success, error = False, exc
        inbox.put(("challenge", action, success, error))

    try:
        if threading.current_thread() is threading.main_thread():
            for signum in (signal.SIGINT, signal.SIGTERM):
                handlers[signum] = signal.signal(signum, shutdown)
        while not stopping.is_set():
            try:
                account = parse_account(client.get_account())
                break
            except HttpClientError as exc:
                if exc.retry_after_seconds is None:
                    raise
                log(f"Account request delayed by HTTP 429 for {exc.retry_after_seconds} seconds")
                deadline = _now() + _retry_ms(exc.retry_after_seconds)
                while not stopping.is_set() and _now() < deadline:
                    _receive(inbox, deadline)
        if stopping.is_set():
            return 0
        coordinator = Coordinator(config, account.user_id)
        log(f"Account connected: {account.user_id}")
        stream.deadline = _now()
        while not stopping.is_set():
            now = _now()
            if stream.deadline is not None and stream.deadline <= now:
                stream.open()
            if challenge_wait is not None and challenge_wait <= now:
                challenge_wait = None
                actions_list = []
                for deferred_ev in deferred_challenge_events:
                    actions_list.extend(coordinator.handle_stream_event(deferred_ev, now))
                deferred_challenge_events.clear()
                actions = tuple(actions_list)
            else:
                actions = ()
            deadline = coordinator.next_wakeup_ms()
            if not actions and deadline is not None and deadline <= now:
                actions = coordinator.handle_tick(now)
            elif not actions:
                kind, *payload = _receive(inbox, deadline, stream.deadline, challenge_wait)
                now = _now()
                actions = ()
                if kind == "shutdown":
                    break
                if kind in ("stream", "connected", "disconnected"):
                    generation = payload[0]
                    if generation != stream.connection_id or stream.stop is None:
                        continue
                if kind == "stream":
                    generation, data, _ = payload
                    event = None if data is None else parse_stream_event(data)
                    if event is not None:
                        stream.attempt = 0
                        if isinstance(event, GameStartEvent):
                            log(
                                f"connection_id={generation} event=GameStartEvent game_id={event.game_id} "
                                f"has_moved={event.has_moved} is_my_turn={event.is_my_turn} seconds_left={event.seconds_left}"
                            )
                        elif isinstance(event, GameFinishEvent):
                            log(f"connection_id={generation} event=GameFinishEvent game_id={event.game_id}")
                        elif isinstance(event, (ChallengeEvent, ChallengeCanceledEvent)):
                            log(f"connection_id={generation} event={type(event).__name__} challenge_id={event.challenge_id}")
                        else:
                            log(f"connection_id={generation} event={type(event).__name__}")
                        if challenge_wait is not None and isinstance(event, ChallengeEvent):
                            deferred_challenge_events.append(event)
                        elif challenge_wait is not None and isinstance(event, ChallengeCanceledEvent):
                            deferred_challenge_events = [
                                ev for ev in deferred_challenge_events if ev.challenge_id != event.challenge_id
                            ]
                            actions = coordinator.handle_stream_event(event, now)
                        else:
                            actions = coordinator.handle_stream_event(event, now)
                elif kind == "connected":
                    log(f"connection_id={payload[0]} connected")
                elif kind == "disconnected":
                    generation, error, _ = payload
                    stream.retire()
                    log(f"connection_id={generation} disconnected error={error}")
                    if (isinstance(error, HttpClientError) and error.status_code is not None
                            and 400 <= error.status_code < 500 and error.status_code != 429):
                        return 1
                    stream.deadline = now + stream.retry_delay(error)
                elif kind == "challenge":
                    action, success, error = payload
                    status_code = getattr(error, "status_code", None)
                    if status_code is not None and 400 <= status_code < 500 and status_code not in (404, 429):
                        log(f"FATAL challenge client error HTTP={status_code} action={action!r} error={error}")
                    else:
                        log(f"{action!r} success={success} HTTP={status_code} error={error}")
                    if isinstance(error, HttpClientError) and error.retry_after_seconds is not None:
                        challenge_wait = max(challenge_wait or 0, now + _retry_ms(error.retry_after_seconds))
                    if isinstance(action, AcceptChallengeAction):
                        actions = coordinator.handle_accept_result(action.challenge_id, success, now)
                elif kind == "progress":
                    coordinator.handle_worker_progress(payload[0])
                elif kind == "exit":
                    game_id, outcome = payload
                    workers.pop(game_id)[0].join()
                    log(f"game_id={game_id} outcome={outcome.value}")
                    actions = coordinator.handle_worker_exit(game_id, outcome, now)
                elif kind == "worker_error":
                    log(f"Worker error: {payload[0]}")

            for action in actions:
                if isinstance(action, SpawnWorkerAction):
                    log(f"spawn game_id={action.game_id} mode={action.mode.value}")
                    events = queue.Queue()
                    workers[action.game_id] = (_start(worker, action, events), events)
                elif isinstance(action, (AcceptChallengeAction, DeclineChallengeAction)):
                    pending_challenges.append(action)
            if challenge_wait is None and pending_challenges:
                challenge_threads = [(thread, stop) for thread, stop in challenge_threads if thread.is_alive()]
                for action in pending_challenges:
                    if (isinstance(action, AcceptChallengeAction)
                            and action.challenge_id not in coordinator.reserved_game_ids):
                        continue
                    log(f"challenge dispatch action={action!r}")
                    stop = _StreamStop()
                    challenge_threads.append((_start(challenge, action, stop), stop))
                pending_challenges.clear()
        return 0
    except Exception as exc:
        log(f"Bot error: {exc}")
        print(redact_secrets(str(exc), token), file=sys.stderr)
        return 1
    finally:
        for _, events in workers.values():
            events.put(("shutdown",))
        for _, stop in challenge_threads:
            stop.set()
        stream.close()
        for thread, _ in workers.values():
            thread.join(timeout=5.0)
        for thread, _ in challenge_threads:
            thread.join(timeout=2.0)
        for signum, previous in handlers.items():
            signal.signal(signum, previous)


def run_self_check(
    *,
    config: BotConfig,
    log_dir: Path,
    expected_net_sha256: str | None = None,
) -> int:
    try:
        with _log_file(log_dir / "lishogi-bot.log") as log:
            with _log_file(log_dir / "games" / "self-check.log") as game_log:
                _check_engine(config, expected_net_sha256, game_log)
            log("Self-check passed")
        return 0
    except Exception as exc:
        print(redact_secrets(f"Self-check failed: {exc}", ""), file=sys.stderr)
        return 1


def _check_engine(config, expected, log):
    if expected is not None and re.fullmatch(r"[0-9a-fA-F]{64}", expected) is None:
        raise ValueError("Expected a 64-digit hexadecimal network SHA-256")
    events = queue.Queue()
    engine = UsiProcess(config.engine.path, events.put)
    sha = None

    def send(line, search_id=None):
        log(f"search_id={search_id} USI > {line}")
        engine.send_line(line, search_id=search_id)

    def expect(marker, search_id=None):
        nonlocal sha
        deadline = _now() + 15_000
        while _now() < deadline:
            try:
                event = events.get(timeout=max(0, deadline - _now()) / 1000)
            except queue.Empty:
                break
            if not isinstance(event, UsiLineEvent):
                raise RuntimeError(f"Engine exited with code {event.returncode} while waiting for {marker}")
            log(f"search_id={event.search_id} USI < {event.line}")
            words = event.line.split()
            if words[:2] == ["info", "string"] and len(words) >= 3:
                if words[2].rstrip(":") == "error":
                    raise RuntimeError(event.line)
                if words[2] == "network_sha256":
                    if len(words) != 4 or re.fullmatch(r"[0-9a-fA-F]{64}", words[3]) is None:
                        raise RuntimeError("Invalid engine network SHA-256")
                    sha = words[3].lower()
            if words and words[0] == marker and (search_id is None or event.search_id == search_id):
                if marker == "bestmove" and len(words) < 2:
                    raise RuntimeError("Engine bestmove is missing a move")
                return
        raise TimeoutError(f"Engine did not emit {marker}")

    closed = False
    try:
        send("usi")
        expect("usiok")
        options = config.engine
        for name, value in (
            ("RuleSet", options.rule_set), ("EvalFile", options.eval_file),
            ("USI_Variant", "chushogi"), ("Threads", options.threads),
            ("USI_Hash", options.usi_hash_mib), ("ByoyomiMargin", options.byoyomi_margin_ms),
            ("DrawValueBlack", options.draw_value_black), ("DrawValueWhite", options.draw_value_white),
        ):
            send(f"setoption name {name} value {value}")
        send("isready")
        expect("readyok")
        if sha is None or (expected is not None and sha != expected.lower()):
            raise RuntimeError("Missing or mismatched engine network SHA-256")
        send("usinewgame")
        send("position startpos")
        send("go movetime 50", 1)
        expect("bestmove", 1)
        send("position startpos moves 8i8h 5d5e")
        send("go ponder btime 5000 wtime 5000 byoyomi 150", 2)
        send("stop", 2)
        expect("bestmove", 2)
        returncode = engine.close(force=False)
        closed = True
        if returncode != 0:
            raise RuntimeError(f"Engine quit with code {returncode}")
    finally:
        if not closed:
            engine.close(force=False)
