<p align="center">
  <img src="https://i.imgur.com/bIxhIuL.png" width="256" alt="Ferrishot Logo" />

**Ferrishot** is a fast, self-hosted URL screenshot API service written in Rust. It captures live web pages using headless browsers (**Google Chrome**, **Microsoft Edge**, **Mozilla Firefox**, **Brave**, or **Chromium**) and returns resized, format-converted images (`PNG`, `JPEG`, or `WebP`) with full control over output dimensions, browser viewport, device scale factor, caching, and synchronous/asynchronous delivery.

---

## Features

- **Multi-Browser Engine Selection**: Choose `chrome`, `edge`, `firefox`, `brave`, `chromium`, or `auto` per request.
- **Output Resizing vs. Viewport Control**:
  - `w` and `h` resize the **captured screenshot image** (keeping the browser viewport untouched).
  - `vpw`, `vph`, and `screen_height` control the **browser viewport** used to lay out and render the page.
- **Flexible Fit Modes**: `cover` (top-aligned center crop, ideal for webpages), `contain`, or `fill`.
- **High-DPI / Retina Rendering**: Configurable `scale` (`0.5` to `3.0`) passed to the browser engine.
- **Full-Page Captures**: Optional `full_page=true` support on Chromium-based browsers.
- **Multiple Output Formats**: `png` (default), `jpeg` (with configurable `quality`), and `webp`.
- **In-Memory TTL Cache & Async Mode**: Automatic caching per parameter combination, `requeue=true` to bypass cache, and `wait=false` for non-blocking `307` placeholder redirects while capturing in the background.
- **Docker Ready**: Multi-stage `Dockerfile` shipping with Chrome, Edge, Brave, Chromium, and Firefox.

---

## API Endpoints

| Method & Path                 | Description                                                                                                                         |
| ----------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| `GET /`                     | Returns service metadata, available endpoints, and supported query parameters as JSON.                                              |
| `GET /health`               | Health check endpoint returning `{"status":"ok"}`.                                                                                |
| `GET /browsers`             | Lists all supported browser engines, whether each is installed on the host, and its detected binary path.                           |
| `GET /snap/{url}`           | Friendly screenshot endpoint supporting unencoded domains, optional `{browser}/`, and optional `{w}x{h}/` or `{w}/` segments. |
| `GET /v1/{url}`             | Screenshot endpoint supporting the same friendly path segments or percent-encoded URLs.                                             |
| `GET /screenshot?url={url}` | Captures a screenshot of the target URL passed as the `url` query parameter.                                                      |
| `GET /favicon/{url}`        | Fetches the site's favicon (`<link rel="icon">` / `apple-touch-icon` / `/favicon.ico`), with optional `size`/`w`/`h`/`format`.    |
| `GET /favicon?url={url}`    | Query-parameter variant of the favicon endpoint.                                                                                  |
| `GET /placeholder.png`      | Lightweight PNG placeholder returned when `wait=false` triggers a background capture.                                             |

### Friendly URL Formats

Both `/snap/...` and `/v1/...` support clean, human-readable URLs without percent-encoding:

- `/snap/example.com` — captures `https://example.com/` with default settings
- `/snap/800x600/example.com` — captures `https://example.com/` and resizes output to `800x600`
- `/snap/640/example.com` — captures `https://example.com/` and resizes width to `640` (proportional height)
- `/snap/firefox/example.com` — captures `https://example.com/` using Firefox
- `/snap/firefox/800x600/example.com?theme=dark&lang=pt-BR` — combines friendly path segments with query parameters (query parameters override path segments if both are given)

> **URL Validation:** Only `http` and `https` URLs with a valid host are accepted. Requests with missing URLs or other schemes (e.g. `file://`, `ftp://`) return `400 Bad Request`.

---

## Query Parameters

### Target & Dimensions

| Parameter | Type        | Default   | Range / Values                   | Description                                                                                                       |
| --------- | ----------- | --------- | -------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| `url`   | `string`  | —        | `http://` or `https://`      | Target URL (required on `/screenshot`; optional if provided in `/v1/{url}`).                                  |
| `w`     | `integer` | —        | `1..=4096`                     | Output screenshot width in pixels. Resizes the final image; if `h` is omitted, height is scaled proportionally. |
| `h`     | `integer` | —        | `1..=4096`                     | Output screenshot height in pixels. Resizes the final image; if `w` is omitted, width is scaled proportionally. |
| `fit`   | `string`  | `cover` | `cover`, `contain`, `fill` | Resize behavior when both `w` and `h` are specified (see [Resizing Behavior](#resizing-behavior)).             |

### Browser Viewport & Rendering

| Parameter         | Type        | Default   | Range / Values                                                       | Description                                                                                                                      |
| ----------------- | ----------- | --------- | -------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `vpw`           | `integer` | `1280`  | `1..=4096`                                                         | Browser viewport width in pixels.                                                                                                |
| `vph`           | `integer` | `960`   | `1..=4096`                                                         | Browser viewport height in pixels.                                                                                               |
| `screen_height` | `integer` | —        | `1..=4096`                                                         | Alias/fallback for `vph` when `vph` is not set.                                                                              |
| `scale`         | `float`   | `1.0`   | `0.5..=3.0`                                                        | Device scale factor (DPR). Uses `Emulation.setDeviceMetricsOverride` on Chromium and `layout.css.devPixelsPerPx` on Firefox. |
| `full_page`     | `boolean` | `false` | `true`, `false`                                                  | Captures beyond the viewport (full scrollable page height) on Chromium-based browsers.                                           |
| `browser`       | `string`  | `auto`  | `auto`, `chrome`, `edge`, `firefox`, `brave`, `chromium` | Selects which browser engine renders the page.                                                                                   |
| `theme`         | `string`  | `auto`  | `auto`, `dark`, `light`                                        | Preferred color scheme (`prefers-color-scheme`). Also accepts `color_scheme` as an alias.                                    |
| `lang`          | `string`  | —        | BCP-47 tag (e.g. `en-US`, `pt-BR`)                               | Sets browser language / `Accept-Language` header and locale.                                                                   |

### Output Format & Caching

| Parameter   | Type        | Default   | Range / Values                        | Description                                                                                                                                                                                  |
| ----------- | ----------- | --------- | ------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `format`  | `string`  | `png`   | `png`, `jpeg` (`jpg`), `webp` | Output image encoding format.                                                                                                                                                                |
| `quality` | `integer` | `85`    | `1..=100`                           | Compression quality for `jpeg` output.                                                                                                                                                     |
| `requeue` | `boolean` | `false` | `true`, `false`                   | Bypasses the in-memory cache and forces a fresh capture.                                                                                                                                     |
| `wait`    | `boolean` | `true`  | `true`, `false`                   | When `true`, waits for the capture and returns `200 OK` with the image. When `false`, queues capture in the background and returns `307 Temporary Redirect` to `/placeholder.png`. |

---

## Resizing Behavior

- **Viewport vs. Output Size**: Passing `w` and/or `h` **only resizes the final screenshot image**; the webpage is always rendered at `vpw x vph` (`1280x960` by default).
- **Only `w` set**: Scales the screenshot proportionally to `w` pixels wide using Lanczos3 filtering.
- **Only `h` set**: Scales the screenshot proportionally to `h` pixels tall using Lanczos3 filtering.
- **Both `w` and `h` set**:
  - `fit=cover` *(default)*: Scales the image proportionally to completely cover `w x h`, then crops horizontally centered and **top-aligned** (`y = 0`) so above-the-fold page headers are preserved.
  - `fit=contain`: Scales the image proportionally to fit inside `w x h` without cropping.
  - `fit=fill`: Stretches/resizes the image to the exact `w x h` dimensions.

---

## Supported Browsers & Detection

When `browser=auto` (default), Ferrishot picks the first available browser in this priority order:

1. `chrome` (`google-chrome`, `chrome`)
2. `edge` (`microsoft-edge`, `msedge`)
3. `brave` (`brave-browser`, `brave`)
4. `chromium` (`chromium`, `chromium`)
5. `firefox` (`firefox`, `firefox`)

**How each engine is driven:**

- **Chromium family (`chrome`, `edge`, `brave`, `chromium`)**: Launched via Chrome DevTools Protocol (`headless_chrome`), configured with `--headless --hide-scrollbars --disable-gpu --no-sandbox --disable-dev-shm-usage` and `Emulation.setDeviceMetricsOverride`.
- **Firefox (`firefox`)**: Launched via `firefox --headless --no-remote -profile <temp_dir> --window-size=<vpw>,<vph> --screenshot <file> <url>` using an isolated temporary profile (with `layout.css.devPixelsPerPx` written to `prefs.js` when `scale != 1.0`).

All captures have a 30-second timeout (`504 Gateway Timeout` if exceeded).

---

## Response Headers & Errors

### Success Headers (`200 OK`)

| Header                | Example                  | Description                                                      |
| --------------------- | ------------------------ | ---------------------------------------------------------------- |
| `Content-Type`        | `image/png`                          | `image/png`, `image/jpeg`, or `image/webp`.                                                      |
| `Cache-Control`       | `public, max-age=86400`              | HTTP cache directive (or `no-store` for placeholders/`307`).                                     |
| `X-Ferrishot-Browser` | `firefox`                            | Actual browser engine used for the capture.                                                      |
| `X-Ferrishot-Cache`   | `HIT` / `MISS`                       | Whether the response was served from Redis / in-memory cache.                                    |
| `X-Ferrishot-Key`     | `0f8e..._a1b2....png`                | Hashed preview image name (`{site_sha256}_{variant_sha256}.{ext}`) stored in Redis for >= 24h.   |
| `X-Ferrishot-Status`  | `QUEUED`                             | Present on `307` responses when `wait=false`.                                                    |

### Error Responses

Errors are returned as JSON:

```json
{
  "error": "invalid request: w must be between 1 and 4096 pixels",
  "status": 400
}
```

| Status Code                   | Meaning                                                           |
| ----------------------------- | ----------------------------------------------------------------- |
| `400 Bad Request`           | Invalid URL, unsupported scheme, or out-of-range query parameter. |
| `422 Unprocessable Entity`  | Requested browser is not installed or could not be located.       |
| `502 Bad Gateway`           | Browser failed to launch, navigate, or produce a screenshot.      |
| `504 Gateway Timeout`       | Capture exceeded the 30-second timeout.                           |
| `500 Internal Server Error` | Image decoding or encoding failure.                               |

---

## Configuration (Environment Variables)

| Variable                  | Default                          | Description                               |
| ------------------------- | -------------------------------- | ----------------------------------------- |
| `FERRISHOT_HOST`          | `0.0.0.0`                        | Bind address for the HTTP server.                                        |
| `FERRISHOT_PORT`          | `3000`                           | TCP port for the HTTP server.                                            |
| `FERRISHOT_CACHE_TTL`     | `86400`                          | Preview cache TTL in seconds (minimum enforced: `86400` / 24 hours).     |
| `FERRISHOT_REDIS_URL`     | —                                | Redis connection URL (falls back to `REDIS_URL`, or in-memory if unset). |
| `RUST_LOG`                | `ferrishot=info,tower_http=info` | Tracing log filter.                                                      |
| `Ferrishot_CHROME_PATH`   | —                               | Custom path to the Chrome binary.         |
| `Ferrishot_EDGE_PATH`     | —                               | Custom path to the Microsoft Edge binary. |
| `Ferrishot_FIREFOX_PATH`  | —                               | Custom path to the Firefox binary.        |
| `Ferrishot_BRAVE_PATH`    | —                               | Custom path to the Brave binary.          |
| `Ferrishot_CHROMIUM_PATH` | —                               | Custom path to the Chromium binary.       |

---

## Running Locally

### Prerequisites

- Rust toolchain (`rustc` / `cargo`, edition 2021)
- At least one supported browser installed (`Chrome`, `Edge`, `Firefox`, `Brave`, or `Chromium`)

### Commands

```bash
# Run unit and integration tests
cargo test

# Start the API server
cargo run --release
```

---

## Docker

The included multi-stage `Dockerfile` builds `Ferrishot` on `rust:1-bookworm` and packages it on `debian:bookworm-slim` with **Redis** (`redis-server` preconfigured for >= 24h preview caching), **Chromium**, and **Firefox ESR** on all architectures, plus **Google Chrome**, **Microsoft Edge**, and **Brave** on `amd64`.

```bash
# Build the image
docker build -t Ferrishot .

# Run the container (1 GB shared memory recommended for Chromium-based browsers)
docker run --rm -p 3000:3000 --shm-size=1g Ferrishot
```

---

## Usage Examples

```bash
# List detected browsers on the host
curl "http://localhost:3000/browsers"

# Capture https://example.com at default viewport (1280x960) and resize screenshot to 800x600
curl "http://localhost:3000/v1/https://example.com?w=800&h=600" -o shot.png

# Capture using Firefox with a custom 1440x900 viewport, resized to 600px wide (auto height)
curl "http://localhost:3000/v1/https://example.com?vpw=1440&vph=900&w=600&browser=firefox" -o firefox.png

# Capture using Microsoft Edge as JPEG with 90% quality and 2x scale
curl "http://localhost:3000/screenshot?url=https://example.com&w=800&h=600&scale=2&format=jpeg&quality=90&browser=edge" -o edge.jpg

# Force fresh capture (bypass cache) using Chrome
curl "http://localhost:3000/screenshot?url=https://example.com&browser=chrome&requeue=true" -o fresh.png

# Non-blocking capture (returns 307 redirect to /placeholder.png while capturing in background)
curl -i "http://localhost:3000/v1/https://example.com?w=800&wait=false"
```
