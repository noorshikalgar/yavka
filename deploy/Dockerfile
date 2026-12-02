# Yavka: one small image with a static server binary and the built web app.
#   docker build -f deploy/Dockerfile -t yavka .

# ---- web app ----
FROM node:22-bookworm-slim AS web
RUN npm install -g pnpm@11.5.2
WORKDIR /src/web
COPY web/package.json web/pnpm-lock.yaml web/pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY web/ ./
RUN pnpm build

# ---- server: a fully static musl binary ----
FROM rust:1-alpine AS server
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock rustfmt.toml ./
COPY crates ./crates
RUN cargo build --release -p yavka-server \
 && mkdir -p /out/data \
 && cp target/release/yavka /out/yavka

# ---- runtime: nothing but the binary, the web app and CA certificates ----
FROM scratch
COPY --from=server /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=server /out/yavka /yavka
COPY --from=web /src/web/build /web
# /data must exist and belong to the app user even before a volume is mounted.
COPY --from=server --chown=10001:10001 /out/data /data
ENV YAVKA_DATA_DIR=/data \
    YAVKA_WEB_DIR=/web \
    YAVKA_BIND=0.0.0.0:8470 \
    RUST_LOG=yavka=info,tower_http=warn
USER 10001:10001
VOLUME /data
EXPOSE 8470
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 CMD ["/yavka", "healthcheck"]
ENTRYPOINT ["/yavka"]
