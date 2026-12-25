# Shortcuts for the commands in docs/developer-guide/setup.md and testing.md. Each target is one cargo command, so
# Windows users without make can run the same line by hand.
#
#   make dev                              debug build, opens on the project list
#   make dev PROJECT=projects/demo.json   ... and opens a project file
#   make dev DB=/tmp/try.db               ... on a scratch library (TINICUT_DB)
#   make run                              the same, optimized (smooth playback)

# Project file to open or render (optional for dev/run).
PROJECT ?=
# SQLite library file; empty: the default in the data folder.
DB ?=
# PostgreSQL for test-pg (the docker container in docs/developer-guide/testing.md).
TEST_POSTGRES_URL ?= postgres://postgres:postgres@localhost:55432/postgres

ENV := $(if $(DB),TINICUT_DB=$(DB))
ARGS := $(if $(PROJECT),-- $(PROJECT))

.DEFAULT_GOAL := help
.PHONY: help dev run render assets fmt lint test test-pg screenshot deny check clean

help: ## List the targets
	@grep -E '^[a-z-]+:.*## ' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  make %-11s %s\n", $$1, $$2}'

dev: ## Run the editor, debug build (fast to compile). PROJECT=file.json DB=library.db
	$(ENV) cargo run -p tinicut-desktop $(ARGS)

run: ## Run the editor, release build. PROJECT=file.json DB=library.db
	$(ENV) cargo run --release -p tinicut-desktop $(ARGS)

render: ## Render a project to MP4 without the UI. PROJECT=file.json (default projects/demo.json)
	cargo run --release -p tinicut-cli -- $(or $(PROJECT),projects/demo.json)

assets: ## Make the sample media in assets/ (needs ffmpeg)
	./scripts/make-assets.sh

fmt: ## Format the code
	cargo fmt --all

lint: ## Format check and clippy, as CI runs them
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings

test: ## All tests on SQLite
	cargo test --workspace

test-pg: ## Database tests on PostgreSQL too. TEST_POSTGRES_URL=...
	TEST_POSTGRES_URL=$(TEST_POSTGRES_URL) cargo test -p db -p tinicut-store

screenshot: ## Render the UI off-screen to out/ui-*.png
	cargo test -p tinicut-desktop screenshot -- --ignored

deny: ## Licenses and advisories (cargo install --locked cargo-deny)
	cargo deny check

check: lint test deny ## Everything CI checks, before a pull request

clean: ## Remove build output
	cargo clean
