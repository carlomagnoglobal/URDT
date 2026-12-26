# Docker image: build, run and publish

One image, `carlomagnoglobal/urdt`: the `urdt serve` playground with all thirteen
engines. The Docker Hub repository is public.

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

## Publish with GitHub Actions

`.github/workflows/docker-publish.yml` uses the repository secrets
`DOCKERHUB_USERNAME` and `DOCKERHUB_TOKEN` (a Read & Write access token).
When the token expires, create a new one and run `gh secret set DOCKERHUB_TOKEN`.

- A pull request that touches the image builds it without pushing.
- A push to `main` that touches the image publishes `latest` and `sha-<commit>`.
- A `v1.2.0` tag publishes `1.2.0`, and also starts the npm release workflow
  (`release.yml`) if that one is enabled.

## Servers

No login is needed: `docker compose pull && docker compose up -d`.
