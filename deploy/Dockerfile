# syntax=docker/dockerfile:1
# Build context is the repository root:  docker build -f deploy/Dockerfile -t mael-server .

FROM rust:1.97-alpine AS build
WORKDIR /src
# Only what the server needs; web/, android/, desktop/ stay out of the context (see .dockerignore).
COPY Cargo.toml Cargo.lock ./
COPY .cargo ./.cargo
COPY crates ./crates
COPY server ./server
# musl targets link statically by default, so the result runs on a distroless base.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p mael-server \
    && install -D target/release/mael-server /out/mael-server \
    && mkdir -p /out/data

FROM gcr.io/distroless/static-debian12:nonroot
COPY --from=build /out/mael-server /usr/local/bin/mael-server
# The data directory must exist and belong to the non-root user (uid 65532) before a volume is mounted over it.
COPY --from=build --chown=65532:65532 /out/data /data
ENV MAEL_BIND=0.0.0.0:8080 \
    MAEL_DATA_DIR=/data \
    MAEL_LOG_FORMAT=json
VOLUME /data
EXPOSE 8080
USER 65532:65532
HEALTHCHECK --interval=30s --timeout=6s --start-period=10s --retries=3 \
    CMD ["/usr/local/bin/mael-server", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/mael-server"]
CMD ["serve"]
