# syntax=docker/dockerfile:1
# minase を lishogi の公開 Bot アカウントとして動かす専用ブリッジの本番イメージ。
# minase は crates.io の固定公開版をビルドし、評価ネットは Hugging Face Hub の固定リビジョンから
# 取得して SHA-256 を照合する。テストスイートや開発用ファイルは含めない。

FROM rust:1.98-bookworm AS minase-build
# target-cpu=native はビルド機の CPU 命令セットに合わせて最適化するため、運用機自身でビルドする。
# LLVM のインライン閾値 1000 は docs/adr/raise-the-llvm-inline-threshold-to-1000.md に基づく。
ENV RUSTFLAGS="-C target-cpu=native -C llvm-args=-inline-threshold=1000"
RUN cargo install minase --version =3.7.0 --locked --bin minase --root /build

FROM python:3.11-slim-bookworm AS runtime
ARG APP_UID
ARG APP_GID
RUN test -n "${APP_UID}" && test -n "${APP_GID}" \
    && groupadd --gid "${APP_GID}" app \
    && useradd --create-home --uid "${APP_UID}" --gid "${APP_GID}" app

WORKDIR /opt/lishogi-bot
COPY --from=minase-build /build/bin/minase /opt/minase/minase
ADD --checksum=sha256:546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7 --chmod=644 \
    https://huggingface.co/stepney141/minase-nets/resolve/c26d6297bfec48871bbba835caf912d7fa35216d/nnue/a/minase-nnue-direct_a_128-lishogi-20261215-546d2085.nnue \
    /opt/minase/eval.nnue
COPY --chmod=644 config.toml /opt/lishogi-bot/config.toml
COPY lishogi_bot /opt/lishogi-bot/lishogi_bot
RUN chmod -R a+rX /opt/minase /opt/lishogi-bot

ENV PYTHONDONTWRITEBYTECODE=1 \
    PYTHONPATH=/opt/lishogi-bot
USER app
ENTRYPOINT ["python3", "-m", "lishogi_bot"]
CMD ["--config", "/opt/lishogi-bot/config.toml", "--log-dir", "/var/log/lishogi-bot"]
