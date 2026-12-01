# ---------- build ----------
FROM rust:1-bookworm AS builder
WORKDIR /app

# Cache dependensi lebih dulu
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && \
    cargo build --release --locked 2>/dev/null || true
RUN rm -rf src

COPY . .
# Cache .sqlx ikut, jadi build tidak butuh database
ENV SQLX_OFFLINE=true
RUN cargo build --release --locked --bin granate

# ---------- runtime ----------
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/granate /app/granate
ENV IAM_BIND=0.0.0.0:4004 PORT=4004
EXPOSE 4004
ENTRYPOINT ["/app/granate"]
