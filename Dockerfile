# rust-tutor numa imagem só: o servidor, o frontend, o Rust, o GDB e o Python.
#
#   docker compose up --build        # e abra http://localhost:4000
#
# ou, sem o compose:
#
#   docker build -t rust-tutor .
#   docker run --rm --init -p 127.0.0.1:4000:4000 \
#     -v rust-tutor-cache:/home/tutor/.cache \
#     -v ~/Projects:/home/tutor/Projects:ro rust-tutor
#
# A versão do Rust é a do rust-toolchain.toml; para outra, --build-arg RUST_VERSION=...

ARG RUST_VERSION=1.99.1
ARG NODE_VERSION=22

# ---------------------------------------------------------------- frontend
FROM node:${NODE_VERSION}-slim AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY web/ ./
RUN npm run build

# ---------------------------------------------------------------- servidor
FROM rust:${RUST_VERSION}-slim-trixie AS server
WORKDIR /src/server
COPY server/ ./
RUN cargo build --release --locked

# ---------------------------------------------------------------- imagem final
# O servidor compila os programas com o rustc e o cargo desta imagem, então ela
# parte da imagem do Rust, com o GDB (que já traz o Python) e o python3.
FROM rust:${RUST_VERSION}-slim-trixie
RUN apt-get update \
    && apt-get install -y --no-install-recommends gdb python3 \
    && rm -rf /var/lib/apt/lists/*

# Um usuário comum (uid 1000, o mesmo do primeiro usuário de quase todo Linux),
# com as pastas que os volumes vão ocupar já criadas no nome dele.
RUN useradd --create-home --uid 1000 tutor \
    && mkdir -p /home/tutor/.cache/rust-tutor /home/tutor/.cache/cargo /home/tutor/Projects \
    && chown -R tutor:tutor /home/tutor

COPY --from=server /src/server/target/release/rust-tutor /usr/local/bin/rust-tutor
COPY rust-toolchain.toml /app/
COPY tracer/ /app/tracer/
COPY examples/ /app/examples/
COPY --from=web /src/web/dist/ /app/web/dist/

# RT_ROOT: onde ficam tracer/, examples/ e web/dist/.
# CARGO_HOME: as dependências baixadas dos projetos ficam no volume do cache;
# os comandos (rustc, cargo) continuam em /usr/local/cargo/bin.
ENV RT_ROOT=/app \
    RT_CONTAINER=1 \
    RT_KEEP_ASLR=1 \
    HOME=/home/tutor \
    CARGO_HOME=/home/tutor/.cache/cargo \
    PATH=/usr/local/cargo/bin:$PATH

USER tutor
WORKDIR /home/tutor
EXPOSE 4000
CMD ["rust-tutor", "serve", "--host", "0.0.0.0", "--port", "4000"]
