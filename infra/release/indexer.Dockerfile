FROM docker.io/library/rust:1.100.1-bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85 AS build
WORKDIR /build
COPY . .
RUN cargo build --locked --release -p orbitra-indexer

FROM docker.io/library/debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e
RUN apt-get update && apt-get install -y --no-install-recommends libssl3 ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /build/target/release/orbitra-indexer /usr/local/bin/orbitra-indexer
COPY --from=build /build/config /etc/orbitra/config
USER 65534:65534
ENTRYPOINT ["orbitra-indexer"]
