"""Bridge to the authenticated client in the Colab CLI environment."""
import argparse
from contextlib import redirect_stdout
import json
import sys
from urllib.parse import urlencode
from urllib.request import Request as HttpRequest, urlopen

from colab_cli.common import state
from google.auth.transport.requests import Request


def account_email(client):
    credentials = client.session.credentials
    if not credentials.valid or not credentials.token:
        credentials.refresh(Request())
    if not credentials.token:
        raise RuntimeError("Colab credentials have no access token")
    body = urlencode({"access_token": credentials.token}).encode("ascii")
    request = HttpRequest(
        "https://oauth2.googleapis.com/tokeninfo",
        data=body,
        headers={"Content-Type": "application/x-www-form-urlencoded"},
    )
    try:
        with urlopen(request, timeout=20) as response:
            email = json.load(response)["email"]
    except (OSError, ValueError, KeyError):
        raise RuntimeError("could not verify Google account email") from None
    if not isinstance(email, str) or not email:
        raise RuntimeError("Google tokeninfo returned an empty email")
    return email


def main():
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("status")
    unassign = commands.add_parser("unassign")
    unassign.add_argument("endpoint")
    unassign.add_argument("expected_account_email")
    args = parser.parse_args()
    with redirect_stdout(sys.stderr):
        client = state.client
        email = account_email(client)
        if args.command == "unassign":
            if email != args.expected_account_email:
                raise RuntimeError("Colab account changed")
            client.unassign(args.endpoint)
            payload = {"unassigned": True}
        else:
            assignments = client.list_assignments()
            info = client.get_consumption_user_info()
            payload = {
                "account_email": email,
                "consumption": {
                    "balance_cu": info.paid_compute_units_balance,
                    "rate_cu_per_hour": info.consumption_rate_hourly,
                    "assignments_count": info.assignments_count,
                },
                "assignments": [
                    {"endpoint": item.endpoint, "accelerator": item.accelerator.name,
                     "variant": item.variant.name, "shape": item.machine_shape.name}
                    for item in assignments
                ],
            }
    print(json.dumps(payload, allow_nan=False))


if __name__ == "__main__":
    main()
