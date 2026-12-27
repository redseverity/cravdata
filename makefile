CARGO ?= cargo
PROFILE ?= release
BIN := target/$(PROFILE)/cravdata
.PHONY: build start clean test lint fmt-check debug
build:
	$(CARGO) build --profile $(PROFILE)
start: build
	./$(BIN) --help
debug:
	$(CARGO) build
test:
	$(CARGO) test
lint:
	$(CARGO) clippy --all-targets --all-features -- -D warnings
fmt-check:
	$(CARGO) fmt --all -- --check
clean:
	$(CARGO) clean
