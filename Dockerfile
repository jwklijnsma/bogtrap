# syntax=docker/dockerfile:1
# Two images from one build:
#   --target gate    bogtrap-gate: the decoys and the check
#   --target panel   bogtrap: the web GUI (Laravel for Rust)
# arm64 is cross-compiled on the build machine, which is many times faster than emulation.

FROM --platform=$BUILDPLATFORM rust:1-bookworm AS build
ARG TARGETARCH
WORKDIR /src
RUN case "$TARGETARCH" in \
      amd64) echo x86_64-unknown-linux-gnu > /target ;; \
      arm64) echo aarch64-unknown-linux-gnu > /target ;; \
      *) echo "unsupported: $TARGETARCH" >&2; exit 1 ;; \
    esac \
 && packages="cmake" \
 && if [ "$TARGETARCH" = arm64 ] && [ "$(uname -m)" = x86_64 ]; then \
      packages="$packages gcc-aarch64-linux-gnu g++-aarch64-linux-gnu libc6-dev-arm64-cross"; \
    elif [ "$TARGETARCH" = amd64 ] && [ "$(uname -m)" = aarch64 ]; then \
      packages="$packages gcc-x86-64-linux-gnu g++-x86-64-linux-gnu libc6-dev-amd64-cross"; \
    fi \
 && apt-get update && apt-get install -y --no-install-recommends $packages && rm -rf /var/lib/apt/lists/* \
 && rustup target add "$(cat /target)"
ENV CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
    CXX_aarch64_unknown_linux_gnu=aarch64-linux-gnu-g++ \
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc \
    CC_x86_64_unknown_linux_gnu=x86_64-linux-gnu-gcc \
    CXX_x86_64_unknown_linux_gnu=x86_64-linux-gnu-g++

# The dependencies in a layer of their own: they take minutes and seldom change.
COPY Cargo.toml Cargo.lock ./
COPY gate/Cargo.toml gate/
RUN mkdir -p src gate/src \
 && echo 'fn main() {}' | tee src/main.rs gate/src/main.rs > /dev/null \
 && touch src/lib.rs gate/src/lib.rs \
 && cargo build --release --locked --workspace --target "$(cat /target)"

COPY . .
ARG APP_VERSION=dev
# Newer than the placeholders above, or cargo would keep those.
RUN find src gate/src database build.rs -type f -exec touch {} + \
 && APP_VERSION="$APP_VERSION" cargo build --release --locked --workspace --target "$(cat /target)" \
 && mkdir -p /out/data \
 && cp "target/$(cat /target)/release/bogtrap" "target/$(cat /target)/release/bogtrap-gate" /out/


FROM gcr.io/distroless/cc-debian12:nonroot AS gate
ARG APP_VERSION=dev
LABEL org.opencontainers.image.title="bogtrap-gate" \
      org.opencontainers.image.description="Decoys for AI attack agents, and the check that keeps caught ones out" \
      org.opencontainers.image.source="https://github.com/jwklijnsma/bogtrap" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.version="${APP_VERSION}"
COPY --from=build --chown=65532:65532 /out/data /data
COPY --from=build /out/bogtrap-gate /usr/local/bin/bogtrap-gate
USER 65532:65532
VOLUME ["/data"]
EXPOSE 7000 7001
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s CMD ["/usr/local/bin/bogtrap-gate", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/bogtrap-gate"]


FROM debian:bookworm-slim AS panel
ARG APP_VERSION=dev
LABEL org.opencontainers.image.title="bogtrap" \
      org.opencontainers.image.description="Web GUI of bogtrap, decoys that catch and block AI attack agents" \
      org.opencontainers.image.source="https://github.com/jwklijnsma/bogtrap" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.version="${APP_VERSION}"
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
 && useradd --uid 65532 --user-group --no-create-home --shell /usr/sbin/nologin app
WORKDIR /app
COPY public public
COPY resources/views resources/views
COPY --from=build /out/bogtrap /usr/local/bin/bogtrap
COPY --chmod=0755 docker/entrypoint.sh /usr/local/bin/bogtrap-entrypoint
COPY --from=build --chown=65532:65532 /out/data /data

# Everything the application writes goes to /data (database, app key), so the image itself can
# be mounted read-only.
ENV APP_NAME=Bogtrap \
    APP_ENV=production \
    APP_DEBUG=false \
    DB_CONNECTION=sqlite \
    DATABASE_URL=sqlite:///data/database.sqlite?mode=rwc&journal_mode=wal&synchronous=normal&busy_timeout=5000 \
    SESSION_DRIVER=database \
    CACHE_STORE=database \
    LOG_CHANNEL=stderr \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8080
USER 65532:65532
VOLUME ["/data"]
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=30s CMD ["bogtrap-entrypoint", "healthcheck"]
ENTRYPOINT ["bogtrap-entrypoint"]
CMD ["serve"]
