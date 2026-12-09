#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 1 || -z $1 ]]; then
    echo 'error: expected exactly one crate name; usage: scripts/ci/check_msrv.sh <crate>' >&2
    exit 1
fi
if [[ -v CARGO_ENCODED_RUSTFLAGS ]]; then
    echo 'error: unset CARGO_ENCODED_RUSTFLAGS so the MSRV check can set RUSTFLAGS' >&2
    exit 1
fi

crate=$1
version=$(cargo metadata --no-deps --format-version 1 | python3 -c '
import json
import sys

crate = sys.argv[1]
metadata = json.load(sys.stdin)
for package in metadata["packages"]:
    if package["name"] == crate and package["id"] in metadata["workspace_members"]:
        if not package["rust_version"]:
            sys.exit(f"error: {crate} does not declare rust-version")
        print(package["rust_version"])
        break
else:
    sys.exit(f"error: crate {crate!r} is not a workspace member")
' "$crate")

wasm_target=wasm32-unknown-unknown
case $crate in
    minase-core)
        configurations=(
            '--lib'
            '--all-targets'
            '--all-targets --all-features'
            "--lib --target $wasm_target"
        )
        ;;
    minase)
        configurations=(
            '--lib --bins'
            '--all-targets'
            '--all-targets --all-features'
            '--lib --no-default-features'
            '--lib --no-default-features --features embedded-pst-search'
            "--lib --target $wasm_target --no-default-features"
            "--lib --target $wasm_target --no-default-features --features embedded-pst-search"
        )
        ;;
    *)
        echo "error: no MSRV check configurations for $crate" >&2
        exit 1
        ;;
esac

rustup toolchain install "$version" --profile minimal
rustup target add "$wasm_target" --toolchain "$version"

results=()
failed=0
for configuration in "${configurations[@]}"; do
    # Split the fixed configuration strings into Cargo arguments without globbing.
    read -r -a args <<< "$configuration"
    if [[ " $configuration " == *" --target $wasm_target "* ]]; then
        flags='-C llvm-args=-inline-threshold=1000'
    else
        flags='-C target-cpu=x86-64'
    fi
    printf '\nChecking %s -p %s (Rust %s)\n' "$configuration" "$crate" "$version"
    if RUSTFLAGS="$flags" cargo "+$version" check --locked "${args[@]}" -p "$crate"; then
        results+=("$configuration -p $crate: ok")
    else
        results+=("$configuration -p $crate: FAILED")
        failed=1
    fi
done

printf '\nMSRV check results (Rust %s):\n' "$version"
printf '%s\n' "${results[@]}"
exit "$failed"
