# syntax=docker/dockerfile:1

FROM rust:1-bookworm AS builder

WORKDIR /app

COPY Cargo.toml Cargo.lock* ./
COPY src ./src

RUN cargo build --release --bin ferrishot

FROM debian:bookworm-slim AS runtime

ENV DEBIAN_FRONTEND=noninteractive \
    FERRISHOT_HOST=0.0.0.0 \
    FERRISHOT_PORT=3000 \
    FERRISHOT_CACHE_TTL=86400 \
    FERRISHOT_REDIS_URL=redis://127.0.0.1:6379/ \
    RUST_LOG=ferrishot=info,tower_http=info

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    gnupg \
    fonts-liberation \
    fonts-noto-color-emoji \
    libasound2 \
    libatk-bridge2.0-0 \
    libatk1.0-0 \
    libcups2 \
    libdbus-1-3 \
    libdrm2 \
    libgbm1 \
    libgtk-3-0 \
    libnspr4 \
    libnss3 \
    libx11-xcb1 \
    libxcomposite1 \
    libxdamage1 \
    libxfixes3 \
    libxkbcommon0 \
    libxrandr2 \
    libxss1 \
    libxtst6 \
    xdg-utils \
    redis-server \
    chromium \
    firefox-esr \
    && if [ ! -e /usr/bin/firefox ] && [ -x /usr/bin/firefox-esr ]; then ln -s /usr/bin/firefox-esr /usr/bin/firefox; fi \
    && rm -rf /var/lib/apt/lists/*

# Install Google Chrome, Microsoft Edge, and Brave Browser on amd64
RUN set -eux; \
    ARCH="$(dpkg --print-architecture)"; \
    if [ "$ARCH" = "amd64" ]; then \
        mkdir -p /etc/apt/keyrings; \
        curl -fsSL https://dl.google.com/linux/linux_signing_key.pub | gpg --dearmor -o /etc/apt/keyrings/google-chrome.gpg; \
        echo "deb [arch=amd64 signed-by=/etc/apt/keyrings/google-chrome.gpg] https://dl.google.com/linux/chrome/deb/ stable main" > /etc/apt/sources.list.d/google-chrome.list; \
        curl -fsSL https://packages.microsoft.com/keys/microsoft.asc | gpg --dearmor -o /etc/apt/keyrings/microsoft-edge.gpg; \
        echo "deb [arch=amd64 signed-by=/etc/apt/keyrings/microsoft-edge.gpg] https://packages.microsoft.com/repos/edge stable main" > /etc/apt/sources.list.d/microsoft-edge.list; \
        curl -fsSL https://brave-browser-apt-release.s3.brave.com/brave-browser-archive-keyring.gpg -o /etc/apt/keyrings/brave-browser.gpg; \
        echo "deb [arch=amd64 signed-by=/etc/apt/keyrings/brave-browser.gpg] https://brave-browser-apt-release.s3.brave.com/ stable main" > /etc/apt/sources.list.d/brave-browser.list; \
        apt-get update; \
        apt-get install -y --no-install-recommends \
            google-chrome-stable \
            microsoft-edge-stable \
            brave-browser; \
        rm -rf /var/lib/apt/lists/*; \
    fi

COPY --from=builder /app/target/release/ferrishot /usr/local/bin/Ferrishot

RUN mkdir -p /data && cat <<'EOF' > /usr/local/bin/docker-entrypoint.sh
#!/bin/sh
set -e

case "${FERRISHOT_REDIS_URL:-}" in
  redis://127.0.0.1*|redis://localhost*)
    redis-server --daemonize yes --dir /data --appendonly yes --bind 127.0.0.1 --port 6379
    i=0
    until redis-cli -h 127.0.0.1 -p 6379 ping >/dev/null 2>&1 || [ "$i" -ge 20 ]; do
      i=$((i + 1))
      sleep 0.1
    done
    ;;
esac

exec /usr/local/bin/Ferrishot "$@"
EOF
RUN chmod +x /usr/local/bin/docker-entrypoint.sh

VOLUME ["/data"]
EXPOSE 3000

HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 \
    CMD curl -fsS http://127.0.0.1:3000/health || exit 1

ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]
