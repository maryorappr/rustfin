FROM rust:1-slim

RUN rustup component add rustfmt clippy
WORKDIR /rustfin
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
RUN cargo fmt --all --check \
    && cargo clippy --workspace --all-targets --locked -- -D warnings \
    && cargo test --workspace --locked \
    && cargo build --release --locked

CMD ["./target/release/rustfin", "--version"]
