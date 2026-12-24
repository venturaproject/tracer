.DEFAULT_GOAL := help
.SHELLFLAGS := -eu -o pipefail -c
SHELL := /bin/bash

.PHONY: help setup up up-edge down restart status logs test test-backend test-edge test-player smoke fmt lint

help: ## Show available development commands
	@awk 'BEGIN {FS = ":.*##"} /^[a-zA-Z0-9_-]+:.*##/ {printf "  %-16s %s\n", $$1, $$2}' $(MAKEFILE_LIST)

setup: ## Create the local .env file if it does not exist
	@test -f .env || cp .env.example .env

up: setup ## Build and start the central stack and local Player
	docker compose --profile player-sim up --build -d
	docker compose up -d --force-recreate prometheus

up-edge: setup ## Build and start the stack including the Edge Agent simulator
	docker compose --profile player-sim --profile edge-sim up --build -d

down: ## Stop containers without deleting persistent volumes
	docker compose --profile edge-sim down

restart: ## Restart currently configured services
	docker compose --profile edge-sim restart

status: ## Show container status
	docker compose --profile edge-sim ps

logs: ## Follow service logs (use SERVICE=api to filter)
	docker compose --profile edge-sim logs -f $(SERVICE)

fmt: ## Check formatting in both Rust workspaces
	cd backend && cargo fmt --check
	cd edge-agent && cargo fmt --check

lint: ## Run Clippy in both Rust workspaces
	cd backend && cargo clippy --workspace --all-targets -- -D warnings
	cd edge-agent && cargo clippy --workspace --all-targets -- -D warnings

test-backend: ## Run central backend Rust tests
	cd backend && cargo test --workspace

test-edge: ## Test Edge Agent layers and its Docker simulator
	./scripts/edge-agent-test.sh

test-player: ## Test the Player cache, interruption, resume, and local range playback
	cd player && npm test

smoke: ## Check the central stack and demo content
	./scripts/smoke-test.sh

test: ## Run Rust, Player, Edge Agent, and end-to-end integration checks
	$(MAKE) up
	$(MAKE) fmt
	$(MAKE) test-backend
	$(MAKE) lint
	$(MAKE) test-player
	$(MAKE) test-edge
	$(MAKE) smoke
