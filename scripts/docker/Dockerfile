FROM rust:1.100

WORKDIR /app

# Installer les dépendances pour egui/eframe
RUN apt-get update && apt-get install -y \
    libxcb-render0-dev \
    libxcb-shape0-dev \
    libxcb-xfixes0-dev \
    libxkbcommon-dev \
    libasound2-dev \
    pkg-config \
    && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml Cargo.lock* ./
COPY build.rs ./
COPY LICENSE ./
COPY src ./src
COPY assets ./assets
COPY examples ./examples
COPY vendor ./vendor

RUN cargo build --release --locked

ENTRYPOINT ["target/release/abcom"]
CMD ["alice"]
