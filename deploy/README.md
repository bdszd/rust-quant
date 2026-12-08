# Production deployment (first iteration)

This deployment layout is intentionally separate from the local development
Compose file. It does not publish PostgreSQL, RabbitMQ, or Backend ports to the
host. Only Caddy publishes HTTP/HTTPS.

## Requirements

- A Linux server with Docker Engine and the Docker Compose plugin.
- A domain name whose A/AAAA records point to the server.
- Firewall rules allowing inbound TCP 80/443 and UDP 443. SSH should be limited
  to trusted administrator addresses.
- Enough disk space for PostgreSQL data, Docker images, and backups.

## Prepare secrets

On the server, from the repository root:

```sh
cp .env.prod.example .env.prod
chmod 600 .env.prod
openssl rand -hex 32
```

Generate two different secrets and replace both placeholder values in
`.env.prod`. Set DOMAIN to the real domain. Hex secrets avoid URL-reserved
characters in the PostgreSQL and AMQP connection strings.

Do not commit or share `.env.prod`.

## Build and validate configuration

```sh
docker compose --env-file .env.prod -f docker-compose.prod.yml config
docker compose --env-file .env.prod -f docker-compose.prod.yml build
```

## Start data services

```sh
docker compose --env-file .env.prod -f docker-compose.prod.yml up -d postgres rabbitmq
```

For a brand-new empty database, run the migration one-shot service:

```sh
docker compose --env-file .env.prod -f docker-compose.prod.yml --profile migrate run --rm backend-migrate
```

For migration from the existing local database, take and verify a PostgreSQL
backup first, restore it into the production database, inspect the restored
data, and only then run the migration command above. Do not overwrite or delete
the local database during this process.

## Start the application

```sh
docker compose --env-file .env.prod -f docker-compose.prod.yml up -d --build backend frontend
docker compose --env-file .env.prod -f docker-compose.prod.yml ps
docker compose --env-file .env.prod -f docker-compose.prod.yml logs --tail=100 backend frontend
```

Caddy obtains and renews HTTPS certificates automatically after DNS and
firewall configuration are correct.

## Important safety notes

- Do not add `ports:` mappings for PostgreSQL, RabbitMQ, or Backend.
- Do not run `docker compose down -v`; the `-v` flag deletes named volumes,
  including persistent database and message-queue data.
- Back up PostgreSQL before application upgrades and before any migration.
- This first iteration intentionally omits Prometheus/Grafana. The existing
  metrics endpoints require administrator authentication, so monitoring needs
  a separate authenticated scrape design before it is added.
- The current personal dataset file-upload feature is not implemented.
