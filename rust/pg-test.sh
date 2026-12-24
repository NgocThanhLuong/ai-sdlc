#!/bin/sh
# Run the PostgreSQL client tests against a real server (docker): plain, and over TLS with a certificate
# made on the spot. Uses a throwaway container, network and volume.
# Usage: sh pg-test.sh        (needs the images postgres:16-alpine and rust:1-bookworm)
set -e
NET=aisdlc-pg-net
NAME=aisdlc-pg-test
VOL=aisdlc-pg-certs
PW=$(od -An -N12 -tx1 /dev/urandom | tr -d ' \n')
cleanup() { docker rm -f "$NAME" >/dev/null 2>&1 || true; docker network rm "$NET" >/dev/null 2>&1 || true; docker volume rm "$VOL" >/dev/null 2>&1 || true; }
trap cleanup EXIT
cleanup
docker network create "$NET" >/dev/null
docker volume create "$VOL" >/dev/null
# a CA and a server certificate for the container's name; the key belongs to the postgres user of the alpine image (uid 70)
MSYS_NO_PATHCONV=1 docker run --rm -v "$VOL:/certs" rust:1-bookworm sh -c "
  cd /certs &&
  openssl req -x509 -newkey rsa:2048 -nodes -keyout ca.key -out ca.pem -days 2 -subj '/CN=aisdlc test CA' >/dev/null 2>&1 &&
  openssl req -newkey rsa:2048 -nodes -keyout server.key -out server.csr -subj '/CN=$NAME' >/dev/null 2>&1 &&
  printf 'subjectAltName=DNS:$NAME\nbasicConstraints=CA:FALSE\n' > ext.cnf &&
  openssl x509 -req -in server.csr -CA ca.pem -CAkey ca.key -CAcreateserial -out server.crt -days 2 -extfile ext.cnf >/dev/null 2>&1 &&
  chown 70:70 server.key server.crt && chmod 600 server.key && chmod 644 ca.pem"
MSYS_NO_PATHCONV=1 docker run -d --name "$NAME" --network "$NET" -v "$VOL:/certs:ro" -e POSTGRES_USER=app -e POSTGRES_DB=shop -e POSTGRES_PASSWORD="$PW" \
  -e POSTGRES_HOST_AUTH_METHOD=scram-sha-256 -e POSTGRES_INITDB_ARGS="--auth-host=scram-sha-256" postgres:16-alpine \
  -c ssl=on -c ssl_cert_file=/certs/server.crt -c ssl_key_file=/certs/server.key >/dev/null
i=0
until docker exec "$NAME" pg_isready -U app -d shop >/dev/null 2>&1; do
  i=$((i + 1)); [ "$i" -gt 60 ] && { echo "postgres did not start"; docker logs "$NAME" | tail -5; exit 1; }
  sleep 1
done
sleep 2
MSYS_NO_PATHCONV=1 docker run --rm --network "$NET" -v "$VOL:/certs:ro" \
  -v "$(cd "$(dirname "$0")" && pwd -W 2>/dev/null || pwd):/src" -w /src \
  -v aisdlc-cargo:/usr/local/cargo/registry -v aisdlc-target:/tmp/target -e CARGO_TARGET_DIR=/tmp/target \
  -e AISDLC_TEST_PG="$NAME:5432:shop:app:$PW" -e AISDLC_TEST_PG_CA=/certs/ca.pem rust:1-bookworm \
  cargo test --bin aisdlc a_real_postgres -- --nocapture
