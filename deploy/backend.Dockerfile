FROM rust:1.96-bookworm AS builder

WORKDIR /app
COPY . .
RUN cargo build -j 1 --locked --release -p quant-backend --bin quant-backend

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home quant

COPY --from=builder /app/target/release/quant-backend /usr/local/bin/quant-backend

USER quant
EXPOSE 8000
ENTRYPOINT ["/usr/local/bin/quant-backend"]
