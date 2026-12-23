.PHONY: build test universal install web

PREFIX ?= /usr/local
TARGETS = aarch64-apple-darwin x86_64-apple-darwin

build:
	cargo build --release

test:
	cargo test

# One binary for Apple silicon and Intel
universal:
	rustup target add $(TARGETS)
	for t in $(TARGETS); do cargo build --release -p gwbasic --target $$t || exit 1; done
	mkdir -p target/universal
	lipo -create -output target/universal/gwbasic $(TARGETS:%=target/%/release/gwbasic)
	lipo -info target/universal/gwbasic

install: build
	install -d $(PREFIX)/bin
	install -m 755 target/release/gwbasic $(PREFIX)/bin/gwbasic

# One page for the browser, web/dist/gwbasic.html. Needs Node.
web:
	rustup target add wasm32-unknown-unknown
	node web/build.mjs
	node web/tests/recorded.mjs
