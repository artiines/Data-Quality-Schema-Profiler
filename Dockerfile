FROM rust:1-slim-bookworm AS builder

WORKDIR /app
COPY Cargo.toml ./
COPY src ./src
COPY web ./web

RUN cargo build --release --bin profiler-web

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/profiler-web /usr/local/bin/profiler-web

ENV PORT=8080
EXPOSE 8080
CMD ["profiler-web"]
