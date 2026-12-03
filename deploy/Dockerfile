# Yavka: one small image with a static server binary and the built web app.
#   docker build -f deploy/Dockerfile -t yavka .
# Multi-arch (amd64 + arm64, e.g. for a Raspberry Pi):
#   docker buildx build -f deploy/Dockerfile --platform linux/amd64,linux/arm64 -t yavka .
# The web app and the server are built once, on the builder's own platform;
# the server is cross-compiled to the target with zig, so no emulation runs
# during the build and the final image is only the binary and the web files.

# ---- web app (the same files for every platform) ----
FROM --platform=$BUILDPLATFORM node:22-bookworm-slim AS web
RUN npm install -g pnpm@11.5.2
WORKDIR /src/web
COPY web/package.json web/pnpm-lock.yaml web/pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY web/ ./
RUN pnpm build

# ---- server: a fully static musl binary for the target platform ----
FROM --platform=$BUILDPLATFORM rust:1-alpine AS server
ARG BUILDARCH
ARG TARGETARCH
RUN apk add --no-cache musl-dev  && if [ "$TARGETARCH" != "$BUILDARCH" ]; then apk add --no-cache zig cargo-zigbuild; fi
RUN case "$TARGETARCH" in       amd64) echo x86_64-unknown-linux-musl ;;       arm64) echo aarch64-unknown-linux-musl ;;       *) echo "Yavka builds for amd64 and arm64, not $TARGETARCH" >&2; exit 1 ;;     esac > /target  && rustup target add "$(cat /target)"
WORKDIR /src
COPY Cargo.toml Cargo.lock rustfmt.toml ./
COPY crates ./crates
# The commit and build date for `yavka --version` and the startup log. There
# is no .git here, so the release workflow passes them in (build arguments).
ARG YAVKA_COMMIT=""
ARG YAVKA_BUILD_DATE=""
RUN T="$(cat /target)"  && if [ "$TARGETARCH" = "$BUILDARCH" ]; then cargo build --release -p yavka-server --target "$T";     else cargo zigbuild --release -p yavka-server --target "$T"; fi  && mkdir -p /out/config /out/data  && chmod 0777 /out/config /out/data  && cp "target/$T/release/yavka" /out/yavka

# ---- runtime: nothing but the binary, the web app and CA certificates ----
FROM scratch
COPY --from=server /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=server /out/yavka /yavka
COPY --from=web /src/web/build /web
# /config holds config.yml (and anything it includes); /data holds the database.
# Both are writable for any user, so `user:` in compose can be your own user.
COPY --from=server --chown=10001:10001 /out/config /config
COPY --from=server --chown=10001:10001 /out/data /data
ENV YAVKA_CONFIG_DIR=/config \
    YAVKA_DATA_DIR=/data \
    YAVKA_WEB_DIR=/web \
    YAVKA_BIND=0.0.0.0:8470
USER 10001:10001
VOLUME ["/config", "/data"]
EXPOSE 8470
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 CMD ["/yavka", "healthcheck"]
ENTRYPOINT ["/yavka"]
