default:
    @just --list

# Start the personal cloud with its own development database.
server:
    bun run dev:server

# Start the native desktop, command line and memory service.
desktop:
    bun run desktop

# Package executables built on this OS.
bundle *args:
    bun run bundle {{args}}

# Check the domain, adapters and desktop.
check:
    cargo fmt --all --check
    cargo clippy --locked --workspace --all-targets -- -D warnings
    bun run check

# Run offline tests. The integration suites are documented separately.
test:
    cargo test --locked --workspace
    bun run test

# Run a full exchange between two new local libraries and an isolated cloud.
verify:
    bun run verify:personal

# Start the user guide.
docs:
    bun run dev:docs

# Shut down development infrastructure, preserving the database.
down:
    bun run dev:infra:down
