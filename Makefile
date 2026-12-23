.PHONY: build test universal install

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
