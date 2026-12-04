# pins

Legacy user pin collection persistence, separate from favorites.

- `src/domain/ports.rs`: persistence contract.
- `src/domain/service.rs`: pin use cases.
- `src/outbound/pg_pin_repo.rs`: PostgreSQL queries and integration tests.

Owns user-scoped listing, upsert, removal and ordering of legacy pins. Entity deletion transactions and authorization extraction stay in their existing owners. Upserts refresh timestamps without changing the index.

- `cargo test -p pins --no-default-features`
- `cargo test -p pins --features postgres` with local MacroDB test setup.
