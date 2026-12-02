# Granate

> *From the Spanish "granate" — pomegranate. Small fruit, packed with goodness.*

A **lightweight headless CMS** written in Rust (Axum + PostgreSQL), intended to run comfortably on a small VPS. Content lives in JSONB columns, media in an S3-compatible store (Minio), and authentication is delegated to an external IAM via JWKS-verified RS256 JWTs — both [Mangosteen](https://github.com/wandyirawan/mangosteen) and [sanca](https://github.com/wandyirawan/sanca) work, chosen purely through configuration.

## Status

**Prototype — not production-ready.** Core content-type/entry/tag CRUD, media upload, the product/variant APIs and delegated JWT verification work, but several gaps remain: the HTML product/blog/sitemap handlers in `src/api/public.rs` are not wired to any route, and the `/products/search` and `/products/{slug}` route patterns overlap. Tests require a live local PostgreSQL test database. See **Not implemented / planned** below for features that do not exist yet.

## Philosophy

- **Minimal footprint** — low memory, small binary, fast startup
- **No bloat** — JSONB content in PostgreSQL, no ORM ceremony
- **Delegated auth** — trusts IAM-issued JWTs; no local users table
- **IAM-agnostic** — works with Mangosteen or sanca (or any JWKS RS256 IAM), selected via env vars
- **API-first** — features are exposed as REST endpoints under `/api/v1`
- **Media management** — image upload with a thumbnail plus catalog/full variants for larger images, stored in Minio
- **Small core, external dependencies** — PostgreSQL, Minio and the IAM are separate services; swapping the IAM only needs configuration

## Architecture

```
┌─────────────────────┐     JWT (RS256)     ┌──────────────────────────┐
│  Mangosteen/sanca   │ ◄────────────────── │        Granate           │
│    (IAM Service)    │                     │      (CMS Service)       │
│                     │                     │                          │
│  DB: SQLite         │                     │  DB: PostgreSQL          │
│  - Users            │                     │  - Content Types         │
│  - Auth             │                     │  - Entries (JSONB)       │
│  - Roles            │                     │  - Tags + Media          │
└─────────────────────┘                     │  - Parent Products       │
                                             │  - Product Variants      │
        ┌────────────────────┐               │  Minio (S3) bucket       │
        │       Salak        │ ◄─────────────│  granate-media           │
        │   (Inventory)      │  COGS/stock   │                          │
        │  Python/FastAPI    │               └──────────────────────────┘
        └────────────────────┘
```

- **No local auth** — tokens are verified against the IAM's JWKS; user info comes from claims
- **No users table** — Granate is stateless regarding identity
- **Separate databases** — each service owns its own data
- **JWKS-based validation** — keys are fetched from `IAM_JWKS_URL` at startup and refreshed on demand when a token carries an unknown `kid` (key rotation does not require a restart)

## Quick Start

### Prerequisites

- Rust 1.80+
- PostgreSQL 16+ (or an existing shared instance; see `docker-compose.yml`)
- Minio (S3-compatible storage for media)
- [Mangosteen](https://github.com/wandyirawan/mangosteen) or [sanca](https://github.com/wandyirawan/sanca) running (provides auth and JWKS)
- Salak (optional, for product enrichment)

### Setup

```bash
# 1. Clone and enter
git clone https://github.com/wandyirawan/granate && cd granate

# 2. Start PostgreSQL + Minio (e.g. the shared saladbuah infra)
#    See: https://github.com/wandyirawan/saladbuah

# 3. Configure environment
cp .env.example .env
# Set the three required values in .env:
#   DATABASE_URL=postgresql://granate:<password>@localhost:5433/granate
#   IAM_URL=http://localhost:4001
#   IAM_JWKS_URL=http://localhost:4001/api/.well-known/jwks.json
# Everything else has a safe local default.

# 4. Run (migrations are applied automatically at startup)
cargo run
```

The server listens on `http://localhost:4004` by default (`PORT`).

### Environment Variables

Read by `src/config.rs`. Only the first three are required; startup fails if any of them is missing.

| Variable | Required | Description | Default |
|---|---|---|---|
| `DATABASE_URL` | Yes | PostgreSQL connection string | — |
| `IAM_URL` | Yes | IAM base URL (Mangosteen or sanca; login/register/me proxying) | — |
| `IAM_JWKS_URL` | Yes | JWKS endpoint used to verify RS256 JWTs | — |
| `IAM_PROFILE_PATH` | No | Path of the token-owner profile endpoint used by `GET /api/v1/auth/me` | `/api/users/me` (Mangosteen) |
| `IAM_APP_SLUG` | No | App slug sent as `app_slug` on login; needed when the IAM is sanca | — |
| `IAM_JWT_ISSUER` | No | Expected `iss` claim; when set it must match | — |
| `IAM_JWT_AUDIENCE` | No | Expected `aud` claim; when set it must match | — |
| `MUTATING_ROLES` | No | Roles allowed to call mutating routes; `*` allows all | `admin,superadmin` |
| `CORS_ALLOWED_ORIGINS` | No | Comma-separated browser origins; `*` allows any | empty (same-origin only) |
| `PUBLIC_BASE_URL` | No | Base URL for absolute links in `sitemap.xml` | `https://localhost:4004` |
| `SALAK_URL` | No | Salak inventory API base URL | `http://localhost:4002` |
| `MINIO_ENDPOINT` | No | Minio endpoint as `host:port` or full URL | `localhost:9000` |
| `MINIO_ACCESS_KEY` | No | Minio access key | — (media disabled if unset) |
| `MINIO_SECRET_KEY` | No | Minio secret key | — (media disabled if unset) |
| `MINIO_BUCKET` | No | S3 bucket, created at startup if absent | `granate-media` |
| `PORT` | No | HTTP listen port | `4004` |
| `TEST_DATABASE_URL` | For tests only | PostgreSQL URL used by the test suite | — |

`RUST_LOG` is optional and only controls tracing verbosity (e.g. `RUST_LOG=granate=debug`); it is not read by `Config`.

> Note: older configs referenced `MANGOSTEEN_JWT_PUBLIC_KEY_FILE` and a checked-in `mangosteen_public_key.pem`. Neither is used — verification goes through `IAM_JWKS_URL`.

> Legacy aliases: the `MANGOSTEEN_URL`, `MANGOSTEEN_JWKS_URL`, `MANGOSTEEN_JWT_ISSUER` and `MANGOSTEEN_JWT_AUDIENCE` variables still work as fallbacks for the corresponding `IAM_*` variables, but prefer the generic names going forward.

## API

Public content routes (`/p/{slug}`, `/blog/{slug}`, `/sitemap.xml`) and `GET /health` need no token. Everything under `/api/v1` except login/register requires an `Authorization: Bearer <token>` header with a valid IAM-issued JWT.

### Public

```bash
GET  /health                      # {"status":"healthy","service":"granate"}
POST /api/v1/auth/login           # proxy to IAM /api/auth/login
POST /api/v1/auth/register        # proxy to IAM /api/auth/register
GET  /p/{slug}                    # HTML product page (published products only)
GET  /blog/{slug}                 # HTML blog post (published entries only)
GET  /sitemap.xml                 # XML sitemap of published products + posts
```

Login/register body: `{"email":"...","password":"..."}` (register also accepts `name`); response: `{"access_token":"...","refresh_token":"...","expires_in":3600}`.

### Protected (require Bearer JWT)

```bash
# Auth
GET    /api/v1/auth/me                  # proxy to the IAM profile endpoint (IAM_PROFILE_PATH)

# Content types
POST   /api/v1/content-types
GET    /api/v1/content-types
GET    /api/v1/content-types/{id}
PUT    /api/v1/content-types/{id}
DELETE /api/v1/content-types/{id}

# Entries
POST   /api/v1/entries
GET    /api/v1/entries
GET    /api/v1/entries/{id}             # entry + attached tags
PUT    /api/v1/entries/{id}
DELETE /api/v1/entries/{id}

# Tags
POST   /api/v1/tags
GET    /api/v1/tags
PUT    /api/v1/tags/{id}                # rename tag
DELETE /api/v1/tags/{id}
POST   /api/v1/entries/{entry_id}/tags/{tag_id}    # attach (idempotent)
DELETE /api/v1/entries/{entry_id}/tags/{tag_id}    # detach (idempotent)

# Media
POST   /api/v1/media/upload             # multipart field "file"; images only, max 10MB
GET    /api/v1/media                    # latest 50 uploads

# Products
GET    /api/v1/products
POST   /api/v1/products
GET    /api/v1/products/slug/{slug}     # variants + Salak enrichment
GET    /api/v1/products/search?q=...    # ILIKE on name/slug, max 20 results
GET    /api/v1/products/{id}
PUT    /api/v1/products/{id}
DELETE /api/v1/products/{id}            # soft delete: status = 'archived'
POST   /api/v1/products/{id}/variants
DELETE /api/v1/products/{id}/variants/{variant_id}
PUT    /api/v1/products/{id}/seo        # update seo_title/description/keywords

# Health (also registered behind auth)
GET    /api/v1/health
```

> Route pattern note: `/products/slug/{slug}` uses a static segment because axum rejects two different parameter names (`{slug}` and `{id}`) at the same position — that combination panics at startup.

`GET /products/slug/{slug}` looks up each variant's SKU in one Salak list call. If Salak is unreachable, `salak_data` is `null` for every variant (graceful degradation).

### Authorization

Mutating routes (`POST`, `PUT`, `PATCH`, `DELETE`) require a token whose `role` is listed in `MUTATING_ROLES`; otherwise the API answers `403`. The `role` claim may be a single string (Mangosteen) or an array (sanca) — both are accepted and membership is checked against every role the token carries. `exp` is always validated, `aud` must always be present, and `iss`/`aud` values are checked when `IAM_JWT_ISSUER` / `IAM_JWT_AUDIENCE` are configured. If the token carries an unknown `kid`, the JWKS is refreshed once before the request is rejected — key rotation in the IAM no longer requires a restart.

### IAM compatibility

| IAM | Notes |
|---|---|
| [Mangosteen](https://github.com/wandyirawan/mangosteen) | Default baseline: `role` is a single string, profile at `/api/users/me`, no `app_slug` needed |
| [sanca](https://github.com/wandyirawan/sanca) | `role` is an array, profile at `/api/auth/me` (set `IAM_PROFILE_PATH=/api/auth/me`), login requires `app_slug` (set `IAM_APP_SLUG=<app-slug>`) |

`GET /api/v1/auth/me` deserializes the profile response tolerantly (`sub` doubles as `id`, missing `email`/`active` get defaults, `role` may be string or array), so both IAM shapes proxy through unchanged. Register sends both `name` (Mangosteen) and `display_name` (sanca) — whichever field an IAM does not know is ignored on its side.

### Media variants

Uploading an image always produces a compressed **original** and a **thumb** (200×200 center crop). Two further variants are produced **only when the source image is larger than the target**:

- **catalog** — only if width or height exceeds 600 px; resized to fit 600×600, aspect ratio preserved
- **full** — only if width or height exceeds 1200 px; resized to fit 1200×1200, aspect ratio preserved

Small images therefore have no catalog/full variants. Files are stored in the Minio bucket under `media/{first-8-uuid-chars}/{uuid}/` and the upload response lists generated variant URLs.

## Not implemented / planned

The following are **not** present in this codebase:

- Webhooks, API keys, scheduled/background jobs, an admin UI, and i18n/localization
- API versioning beyond the `/api/v1` path prefix
- Fine-grained permission scopes: `scope` claims are parsed but only `role` membership is enforced
- Pluggable storage backends: PostgreSQL and Minio are currently fixed choices (the IAM is already swappable via env)
- Media upload requires `MINIO_ACCESS_KEY`/`MINIO_SECRET_KEY`; without them the feature is disabled (there is no default credential)

## Database

Tables created by the migrations in `migrations/`:

| Table | Purpose |
|---|---|
| `content_types` | Content type definitions (JSONB schema) |
| `entries` | Content entries (JSONB `data` and `meta`) |
| `tags`, `entry_tags` | Taxonomy tags and their entry links |
| `media`, `media_variants` | Uploaded images and their generated variants |
| `parent_products` | Groupable products; SEO fields live here |
| `product_variants` | SKUs linked to a parent product and a Salak SKU |
| `product_pages`, `product_blog_links` | Kept in the schema for future use; not used by current handlers |

Migrations run automatically at startup. Their version prefixes must stay unique — sqlx stores the version as a primary key, so two files sharing a prefix make a fresh database fail to migrate.

## Auth Flow

1. `POST /api/v1/auth/login` (or `/register`) proxies to the IAM and returns its JWT pair.
2. Protected requests include `Authorization: Bearer <access_token>`.
3. The middleware reads the token's `kid`, verifies the RS256 signature against the JWKS, refreshes the JWKS once if the `kid` is unknown, and inserts claims (`sub`, `email`, `role`, `scope`, `exp`) into the request.
4. Mutating routes additionally require a role listed in `MUTATING_ROLES`; `GET /api/v1/auth/me` proxies the token to the IAM profile endpoint (`IAM_PROFILE_PATH`).

There is no local user store: authorization is derived from the IAM token, and the role check is the only policy enforced locally.

## Seed Data

Dummy data for Toko Busana Muslim — 10 products, 58 variants:

```bash
psql "postgresql://granate:<password>@localhost:5433/granate" < seeds/seed_busana_muslim.sql
```

| Kategori | Produk | Varian |
|---|---|---|
| Pria | Baju Koko, Kemeja, Celana, Sarung, Peci | 7+7+7+3+3 |
| Wanita | Gamis, Hijab Instan, Tunik, Rok, Cardigan | 8+5+7+6+5 |

## Testing

The suite covers handler behaviour plus HTTP-level tests that build the same router as `main.rs` (these catch extension-wiring bugs). It needs PostgreSQL with migrations applied:

```bash
make db                                            # postgres 18 on port 5433
DATABASE_URL="postgresql://granate:<password>@localhost:5433/granate_test" \
TEST_DATABASE_URL="postgresql://granate:<password>@localhost:5433/granate_test" \
  cargo sqlx migrate run
cargo test -- --test-threads=1
```

`--test-threads=1` is needed because tests share the same database. `make test` runs the same command with the cache offline.

## Stack

| Layer | Choice |
|---|---|
| HTTP framework | [Axum](https://github.com/tokio-rs/axum) 0.8 |
| Async runtime | [Tokio](https://tokio.rs) |
| Database driver | [SQLx](https://github.com/launchbadge/sqlx) + PostgreSQL |
| Object storage | [aws-sdk-s3](https://github.com/awslabs/aws-sdk-rust) + Minio |
| Image processing | [image](https://github.com/image-rs/image) 0.25 |
| Auth | JWKS + RS256 JWT via [jsonwebtoken](https://github.com/Keats/jsonwebtoken) |
| Serialization | [Serde](https://serde.rs) + JSONB |
| Observability | [Tracing](https://github.com/tokio-rs/tracing) |

## Pomegranate Full Stack

Granate is the **body/CMS** of **Pomegranate** (🍎), combined with **Pome** (head frontend):

- **Pome** (Head) → Bun + Hono + HTMX + Alpine.js + Pico CSS
- **Granate** (Body) → Rust + Axum + PostgreSQL (this repo)
- **Mangosteen** (Auth) → Go + Fiber + SQLite — or sanca (Rust), chosen via env
- **Salak** (Product) → Python + FastAPI + Granian
- **Kelapa** (Ecommerce) → Elixir + Phoenix + Elm

See: https://github.com/wandyirawan/saladbuah

## License

MIT
