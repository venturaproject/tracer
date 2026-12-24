FROM rust:1.100-bookworm AS build
WORKDIR /app
COPY edge-agent/ .
RUN cargo build --release -p tracer-edge-server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && mkdir -p /var/lib/tracer-agent \
    && chown -R 10001:10001 /var/lib/tracer-agent
COPY --from=build /app/target/release/tracer-edge-server /usr/local/bin/tracer-edge-server
USER 10001:10001
ENV TRACER_AGENT_BIND=0.0.0.0:8180
ENV TRACER_AGENT_DB=/var/lib/tracer-agent/edge-agent.sqlite
EXPOSE 8180
ENTRYPOINT ["tracer-edge-server"]
