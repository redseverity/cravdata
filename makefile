CARGO ?= cargo
PROFILE ?= release
BIN := target/$(PROFILE)/cravdata
.PHONY: build start clean test lint fmt-check debug quality bench
build:
	$(CARGO) build --locked --profile $(PROFILE)
start: build
	./$(BIN) --help
debug:
	$(CARGO) build --locked
test:
	$(CARGO) test --locked --all-targets
lint:
	$(CARGO) clippy --locked --all-targets --all-features -- -D warnings
fmt-check:
	$(CARGO) fmt --all -- --check
quality: fmt-check test lint build
clean:
	$(CARGO) clean

bench:
	cargo bench --locked --bench throughput
