# phactory. Run `make help` for the targets.

# The one place the Ghostty library is pinned. The checksum is the one in the
# release's own SHA256SUMS, copied here so a changed file on the server fails.
GHOSTTY_VT_VERSION := 1.1.0
GHOSTTY_VT_SHA256  := b5f38b438b152a9814ecb17b97b8303e61a56533613034f4486af4395def236a
GHOSTTY_VT_URL     := https://release.files.ghostty.org/libghostty-vt/$(GHOSTTY_VT_VERSION)/ghostty-vt-$(GHOSTTY_VT_VERSION).xcframework.zip
GHOSTTY_DIR        := deps/ghostty-vt

PH := target/release/ph

.PHONY: help setup build clean

help: ## Show the targets
	@grep -E '^[a-z-]+:.*## ' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  make %-14s %s\n", $$1, $$2}'

setup: ## Fetch the pinned libghostty-vt into deps/ (checksum verified) and the Rust crates
	@if [ "$$(cat $(GHOSTTY_DIR)/VERSION 2>/dev/null)" = "$(GHOSTTY_VT_VERSION)" ]; then \
		echo "libghostty-vt $(GHOSTTY_VT_VERSION) is already in $(GHOSTTY_DIR)"; \
	else \
		set -e; rm -rf deps/dl $(GHOSTTY_DIR); mkdir -p deps/dl $(GHOSTTY_DIR)/lib; \
		echo "downloading libghostty-vt $(GHOSTTY_VT_VERSION)"; \
		curl -fsSL -o deps/dl/vt.zip $(GHOSTTY_VT_URL); \
		echo "$(GHOSTTY_VT_SHA256)  deps/dl/vt.zip" | shasum -a 256 -c -; \
		unzip -q deps/dl/vt.zip -d deps/dl; \
		cp deps/dl/ghostty-vt.xcframework/macos-arm64_x86_64/libghostty-vt.a $(GHOSTTY_DIR)/lib/; \
		cp -R deps/dl/ghostty-vt.xcframework/macos-arm64_x86_64/Headers $(GHOSTTY_DIR)/include; \
		echo $(GHOSTTY_VT_VERSION) > $(GHOSTTY_DIR)/VERSION; rm -rf deps/dl; \
	fi
	cargo fetch --locked

build: ## Build the ph binary (target/release/ph)
	cargo build --release --locked

clean: ## Remove build output and test leftovers (keeps deps/)
	cargo clean
	rm -rf tmp/runner tmp/dev
