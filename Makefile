SHELL := /bin/bash
.PHONY: build test lint run icon dmg dmg-plain clean

ICON_DIR := crates/tiltrs-app/assets/generated
ICNS := $(ICON_DIR)/tiltrs.icns
VERSION = $(shell cargo pkgid -p tiltrs-app | sed "s/.*[\#@]//")
DMG = target/packager/tiltrs_$(VERSION)_aarch64.dmg

# Keep the home directory of the build machine out of the release binary.
build run dmg dmg-plain: export RUSTFLAGS := --remap-path-prefix=$(HOME)=/home

build:
	cargo build --workspace --release

test:
	cargo test --workspace

lint:
	cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings

run:
	cargo run -p tiltrs-app --release

icon: $(ICNS)

$(ICNS): crates/tiltrs-app/examples/gen_icon.rs
	mkdir -p $(ICON_DIR)
	cargo run -q -p tiltrs-app --example gen_icon -- $(ICON_DIR)/tiltrs-1024.png
	rm -rf $(ICON_DIR)/tiltrs.iconset
	mkdir -p $(ICON_DIR)/tiltrs.iconset
	for s in 16 32 128 256 512; do \
	  sips -z $$s $$s $(ICON_DIR)/tiltrs-1024.png --out $(ICON_DIR)/tiltrs.iconset/icon_$${s}x$${s}.png >/dev/null; \
	  d=$$((s*2)); \
	  sips -z $$d $$d $(ICON_DIR)/tiltrs-1024.png --out $(ICON_DIR)/tiltrs.iconset/icon_$${s}x$${s}@2x.png >/dev/null; \
	done
	iconutil -c icns $(ICON_DIR)/tiltrs.iconset -o $(ICNS)

dmg: icon
	@[ "$$(uname -m)" = "arm64" ] || { echo "dmg target needs an arm64 host"; exit 1; }
	@cargo packager --version >/dev/null 2>&1 || { echo "Run: cargo install cargo-packager --locked"; exit 1; }
	cd crates/tiltrs-app && cargo packager --release --formats dmg
	@echo $(DMG)

dmg-plain: icon
	@[ "$$(uname -m)" = "arm64" ] || { echo "dmg-plain target needs an arm64 host"; exit 1; }
	@cargo packager --version >/dev/null 2>&1 || { echo "Run: cargo install cargo-packager --locked"; exit 1; }
	cd crates/tiltrs-app && cargo packager --release --formats app
	rm -rf target/dmg-staging
	mkdir -p target/dmg-staging
	cp -R target/packager/tiltrs.app target/dmg-staging/
	ln -s /Applications target/dmg-staging/Applications
	rm -f $(DMG)
	hdiutil create -volname tiltrs -srcfolder target/dmg-staging -ov -format UDZO $(DMG)
	@echo $(DMG)

clean:
	cargo clean
	rm -rf $(ICON_DIR)
