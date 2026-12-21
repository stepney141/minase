"""Command-line entry point for the Lishogi bot bridge (--config, --log-dir, --self-check, --expected-net-sha256)."""

from __future__ import annotations

import argparse
import os
import sys
from pathlib import Path

from lishogi_bot.config import load_config, parse_bot_token
from lishogi_bot.http_client import redact_secrets
from lishogi_bot.runner import run_bot, run_self_check


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--config", type=Path, default=Path("config.toml"))
    parser.add_argument("--log-dir", type=Path, default=Path("/var/log/lishogi-bot"))
    parser.add_argument("--self-check", action="store_true")
    parser.add_argument("--expected-net-sha256")
    args = parser.parse_args(argv)
    token = ""
    try:
        config = load_config(args.config)
        if args.self_check:
            return run_self_check(
                config=config, log_dir=args.log_dir, expected_net_sha256=args.expected_net_sha256,
            )
        token = parse_bot_token(os.environ)
        return run_bot(config=config, token=token, log_dir=args.log_dir)
    except (OSError, ValueError, RuntimeError) as exc:
        if not args.self_check and not token and "LISHOGI_BOT_TOKEN" in os.environ:
            token = os.environ["LISHOGI_BOT_TOKEN"]
        print(redact_secrets(str(exc), token), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
