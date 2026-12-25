# Docker image: build, run and publish

One image, `carlomagnoglobal/lis:dk-urdt-playground`: the `urdt serve` playground
with all thirteen engines. The repository is private and shared between projects,
so URDT tags always start with `dk-urdt-`. Never use `latest` or `dk-lis-*`.

## Build and run

```bash
docker compose build
docker compose up -d
```

Open http://localhost:4870/. The port is published on 127.0.0.1 only: the
playground runs regex engines for anyone who can reach it and has no login.

```bash
docker exec dk-urdt-playground node src/cli.js doctor   # all 13 should be ready
docker compose down
```

`doctor` prints an SDK message instead of a version for `.NET`, because the image
has only the .NET runtime. The engine itself works.

The examples are kept in SQLite at `/data/examples.db`, on the
`dk-urdt-examples` volume. Add, edit, delete and restore them in the playground,
under **Examples**. Changes survive restarts and image updates;
`docker compose down -v` deletes them. There is no login, so keep the port on
127.0.0.1. Back up with:

```bash
docker cp dk-urdt-playground:/data/examples.db ./examples-backup.db
```

## Publish by hand

```bash
docker login -u carlomagnoglobal    # paste a Read & Write access token
docker compose push
```

## Publish with GitHub Actions (January 2027 or later)

Workflows are off for now. The draft is `docs/docker-publish.yml`.

1. Set the secrets:
   ```bash
   gh secret set DOCKERHUB_USERNAME --body "carlomagnoglobal"
   gh secret set DOCKERHUB_TOKEN     # paste the token, then Ctrl+D
   ```
2. `git mv docs/docker-publish.yml .github/workflows/docker-publish.yml`,
   remove the DRAFT comment, and open a pull request. It builds without pushing.

A push to `main` publishes `dk-urdt-playground` and `dk-urdt-playground-<sha>`.
A `v1.2.0` tag publishes `dk-urdt-playground-1.2.0`, and also starts the npm
release workflow (`release.yml`) if that one is enabled.

## Servers

Use a Read-only token: `docker login -u carlomagnoglobal`, then
`docker compose pull && docker compose up -d`.
