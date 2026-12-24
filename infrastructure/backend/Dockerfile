FROM rust:1.100-bookworm AS build
WORKDIR /app
COPY backend/ .
RUN cargo build --release -p tracer-server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /app/target/release/tracer-server /usr/local/bin/tracer-server
USER 10001:10001
EXPOSE 8000
ENTRYPOINT ["tracer-server"]
