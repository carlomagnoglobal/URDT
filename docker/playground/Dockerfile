# URDT playground (`urdt serve`) with all thirteen regex engines.
# Build from the repository root:
#   docker build -f docker/playground/Dockerfile -t carlomagnoglobal/lis:dk-urdt-playground .
# Same Ubuntu release as CI, so the engines match the measured flavor tables.

FROM node:22-bookworm-slim AS node
FROM rust:1-bookworm AS rust
FROM golang:1-bookworm AS golang

# ---- build: WASM core and compiled engine helpers ---------------------------
FROM ubuntu:24.04 AS build
RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential ca-certificates pkg-config \
      clang lld llvm wasi-libc libclang-rt-dev-wasm32 \
      dotnet-sdk-8.0 openjdk-21-jdk-headless libicu-dev
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules /usr/local/lib/node_modules
COPY --from=rust /usr/local/cargo /usr/local/cargo
COPY --from=rust /usr/local/rustup /usr/local/rustup
COPY --from=golang /usr/local/go /usr/local/go
ENV CARGO_HOME=/usr/local/cargo RUSTUP_HOME=/usr/local/rustup \
    PATH=/usr/local/cargo/bin:/usr/local/go/bin:$PATH \
    DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
 && rustup target add wasm32-unknown-unknown wasm32-wasip1 \
 && cargo install wasm-pack --locked \
 && npm install -g binaryen@118 \
 && ln -sf /usr/local/bin/wasm-opt /usr/bin/wasm-opt 2>/dev/null || true

WORKDIR /src
COPY urdt-core-rs urdt-core-rs
COPY urdt-node-orchestrator urdt-node-orchestrator
RUN cd urdt-core-rs \
 && wasm-pack build --target nodejs --out-dir ../urdt-node-orchestrator/native/urdt-wasm
RUN cd urdt-node-orchestrator \
 && npm ci --omit=dev \
 && node src/cli.js build-engines --strict \
 && rm -rf engines/pcre2/target engines/posix/target engines/dotnet/obj tests

# ---- runtime ----------------------------------------------------------------
FROM ubuntu:24.04
RUN apt-get update && apt-get install -y --no-install-recommends \
      perl python3 ruby emacs-nox \
      openjdk-21-jre-headless dotnet-runtime-8.0 libicu74 libstdc++6 \
 && rm -rf /var/lib/apt/lists/*
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=build /src/urdt-node-orchestrator /opt/urdt
ENV NODE_ENV=production DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1 HOME=/tmp
# Examples are kept in SQLite (node:sqlite, still marked experimental in Node 22),
# on a volume so that changes made in the playground survive.
RUN mkdir /data && chown 10001:10001 /data
VOLUME /data
ENV URDT_EXAMPLES_DB=/data/examples.db NODE_OPTIONS=--disable-warning=ExperimentalWarning
WORKDIR /opt/urdt
USER 10001:10001
EXPOSE 4870
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s \
  CMD ["node", "-e", "fetch('http://127.0.0.1:4870/api/flavors').then(r=>process.exit(r.ok?0:1),()=>process.exit(1))"]
# 0.0.0.0 is inside the container; publish the port on 127.0.0.1 only.
CMD ["node", "src/cli.js", "serve", "--host", "0.0.0.0", "--port", "4870"]
