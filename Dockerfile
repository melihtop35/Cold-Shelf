FROM node:22-bookworm-slim AS node_base

FROM rust:1-bookworm

# Copy Node.js + npm from official Node 22 image
COPY --from=node_base /usr/local/bin/node /usr/local/bin/node
COPY --from=node_base /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -sf /usr/local/lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
    && ln -sf /usr/local/lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx

# Install Tauri v2 Linux system dependencies
RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    build-essential \
    cmake \
    curl \
    wget \
    file \
    libssl-dev \
    libgtk-3-dev \
    libwebkit2gtk-4.1-dev \
    libayatana-appindicator3-dev \
    librsvg2-dev \
    libxdo-dev \
    libsecret-1-dev \
    patchelf \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Install Rust linting and formatting tools
RUN rustup component add clippy rustfmt

WORKDIR /workspace
ENV CARGO_TARGET_DIR=/cargo-target

# Pre-populate Linux node_modules inside container volume
COPY package.json package-lock.json ./
RUN npm ci

EXPOSE 1420

CMD ["npm", "run", "dev", "--", "--host", "0.0.0.0"]
