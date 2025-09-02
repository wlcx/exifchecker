FROM rust:alpine AS builder

WORKDIR /usr/src/myapp
COPY Cargo.toml Cargo.lock .
COPY src src

RUN apk add --no-cache musl-dev
RUN cargo install --path .

FROM alpine
COPY --from=builder /usr/local/cargo/bin/exifchecker /usr/local/bin/exifchecker
ENV RUST_LOG=info
ENTRYPOINT ["/usr/local/bin/exifchecker", "check"]
