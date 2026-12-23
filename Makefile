# phactory. Run `make help` for the targets.

# The one place the Ghostty library is pinned. The checksum is the one in the
# release's own SHA256SUMS, copied here so a changed file on the server fails.
GHOSTTY_VT_VERSION := 1.1.0
GHOSTTY_VT_SHA256  := b5f38b438b152a9814ecb17b97b8303e61a56533613034f4486af4395def236a
GHOSTTY_VT_URL     := https://release.files.ghostty.org/libghostty-vt/$(GHOSTTY_VT_VERSION)/ghostty-vt-$(GHOSTTY_VT_VERSION).xcframework.zip
GHOSTTY_DIR        := deps/ghostty-vt

PH := target/release/ph
RUNNER := target/tools/release/runner
# The test tools are a crate of their own that shares nothing with ph.
TOOLS := --manifest-path tools/runner/Cargo.toml
# And so is the app that shows banners, the only thing here with other people's
# macOS bindings in it.
HELPER := --manifest-path helper/Cargo.toml --target-dir target/helper
APP := target/helper/φactory.app
BASELINE := tools/runner/bench-baseline.json
DAEMON_CMD := $(CURDIR)/$(PH) daemon {sock} {state} {log} {restore}
DEV_SOCK := $(HOME)/.ph-dev.sock

# The runner puts test sockets at ~/.ph-test-*.sock (macOS caps socket paths
# at 104 bytes, so they cannot live in the worktree; PH_SOCK_PREFIX changes
# the name) and everything else under tmp/runner.
export PH_RUNNER_TMP := $(CURDIR)/tmp/runner
# The runner starts the real client and the ph commands from this binary.
export PH_BIN := $(CURDIR)/$(PH)
# The tests run the helper without its app, where it can only write to a file.
export PH_NOTIFY_HELPER := $(CURDIR)/target/helper/release/phactory-notify

.DEFAULT_GOAL := help
.PHONY: help setup build install reinstall helper helper-sign tools test lint shader-check battery battery-quick bench bench-update run clean ffi modgraph walkthrough review start serve tests

# Aliases, so the usual names work too. `install` is not one: here it puts
# the built ph on your PATH.
start serve: run
tests: test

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
	cargo fetch --locked $(TOOLS)
	cargo fetch --locked --manifest-path helper/Cargo.toml

# A fresh clone has no libghostty-vt yet, and build.rs cannot link without
# it, so anything that compiles fetches it first (once).
$(GHOSTTY_DIR)/VERSION:
	$(MAKE) setup

build: | $(GHOSTTY_DIR)/VERSION ## Build the ph binary (target/release/ph)
	cargo build --release --locked

install: build ## Copy ph to ~/.local/bin (it must exist and be on your PATH)
	@case ":$$PATH:" in *":$(HOME)/.local/bin:"*) ;; *) echo "~/.local/bin is not on your PATH; copy $(PH) somewhere that is"; exit 1;; esac
	@test -d $(HOME)/.local/bin || { echo "~/.local/bin does not exist; copy $(PH) somewhere on your PATH"; exit 1; }
	cp $(PH) $(HOME)/.local/bin/ph
	@echo "installed $(HOME)/.local/bin/ph. A daemon from an older build keeps running: ph tells you how to stop it."

# A bridge until ph can reload itself: install, then stop the real daemon so the
# next `ph` starts the new build. SIGTERM keeps the layout, so tabs and splits
# come back and agents are resumed; running programs and scrollback are lost.
# The match names the real socket, so test daemons on other sockets are left alone.
reinstall: install ## Install, then stop the running daemon (layout kept); run ph again
	@pkill -TERM -f "ph daemon $(HOME)/.ph/ph.sock" && echo "stopped the old daemon; run ph to start the new build" || echo "no daemon was running; run ph"

helper: ## Build φactory.app, which shows the banners (target/helper), signed ad hoc
	cargo build --release --locked $(HELPER)
	@helper/bundle.sh target/helper/release/phactory-notify target/helper
	@echo "next: make helper-sign, then target/release/ph notify install"

# Uses the owner's keychain, so only he runs it. macOS may ask for his password.
helper-sign: ## Sign φactory.app with your Apple Development identity, after saying which
	@test -d $(APP) || { echo "no $(APP) yet: make helper"; exit 1; }
	@set -- $$(security find-identity -v -p codesigning | grep '"Apple Development' | head -1); \
	test -n "$$2" || { echo "no Apple Development identity in your keychain; the ad hoc signature stays, which works on this Mac"; exit 1; }; \
	id=$$2; shift 2; echo "signing $(APP) with $$* ($$id)"; \
	echo "macOS may ask whether codesign may use the key: that is this command"; \
	codesign --force --timestamp=none -s $$id $(APP) && codesign --verify --strict $(APP) && echo "signed. next: target/release/ph notify install"

tools: ## Build the test runner and the fake programs (target/tools)
	cargo build --release --locked $(TOOLS) --target-dir target/tools
	cargo build --release --locked $(HELPER)

test: build tools ## Run every workflow in tests/workflows against ph (and the binding's one test)
	@mkdir -p tmp
	cargo test --locked --quiet
	$(RUNNER) run --daemon-cmd '$(DAEMON_CMD)' --workflows tests/workflows --json tmp/test.json

lint: | $(GHOSTTY_DIR)/VERSION ## Clippy with warnings as errors and the module graph, the check before every commit
	cargo clippy --all-targets --locked -- -D warnings
	cargo clippy --all-targets --locked $(TOOLS) --target-dir target/tools -- -D warnings
	cargo clippy --all-targets --locked $(HELPER) -- -D warnings
	python3 tools/modgraph.py check

# Not part of `make test`: it needs OpenGL and Python packages, which it puts
# in tmp/venv. Run it after every change to the shader or to src/fx.rs.
shader-check: build tools ## Run the Ghostty shader off screen: it compiles, and never hides a pane
	@test -x tmp/venv/bin/python || python3 -m venv tmp/venv
	@tmp/venv/bin/python -c "import moderngl, numpy, PIL, pyte" 2>/dev/null || tmp/venv/bin/python -m pip install --quiet moderngl numpy pillow pyte
	tmp/venv/bin/python tools/shadercheck.py

modgraph: ## Write the module graph in adrs/README.md again from src/ (say why it changed in the commit)
	python3 tools/modgraph.py

walkthrough: | $(GHOSTTY_DIR)/VERSION ## Rebuild docs/walkthrough.html from docs/walkthrough-src/ and the code
	python3 docs/walkthrough-src/build.py

review: ## Build and open the page of what waits on the owner (docs/review.html, and REVIEW.md) from docs/review-src/
	python3 docs/review-src/build.py
	open docs/review.html

battery: build tools ## The full robustness battery, 10-minute soak included (about 11 minutes)
	@mkdir -p tmp
	$(RUNNER) battery --daemon-cmd '$(DAEMON_CMD)' --json tmp/battery.json

battery-quick: build tools ## A shortened battery for use while developing (about 2 minutes)
	@mkdir -p tmp
	$(RUNNER) battery --daemon-cmd '$(DAEMON_CMD)' --soak-seconds 60 --scale 0.1 --json tmp/battery-quick.json

bench: build tools ## Speed against tmux: what the owner expects, and no worse than the stored baseline (about a minute)
	@mkdir -p tmp
	$(RUNNER) bench --daemon-cmd '$(DAEMON_CMD)' --baseline $(BASELINE) --json tmp/bench.json

bench-update: build tools ## Rewrite the speed baseline; the commit must say why
	@mkdir -p tmp
	$(RUNNER) bench-update --daemon-cmd '$(DAEMON_CMD)' --baseline $(BASELINE) --json tmp/bench.json

run: build ## Start a daemon on ~/.ph-dev.sock in the foreground (Ctrl-C stops it)
	@mkdir -p tmp/dev
	@echo "ph daemon on $(DEV_SOCK), state and log in tmp/dev. Stop it with Ctrl-C."
	@echo "Try: $(PH) do $(DEV_SOCK) '{\"op\":\"newtab\"}'  and  $(PH) do $(DEV_SOCK) '{\"op\":\"state\"}'"
	$(PH) daemon $(DEV_SOCK) tmp/dev/state.json tmp/dev/ph.log restore

ffi: ## Regenerate src/vt/ffi.rs from the library's headers (needs bindgen-cli; read the diff)
	tools/gen-ffi.sh

clean: ## Remove build output and test leftovers (keeps deps/)
	cargo clean
	rm -rf tmp/runner tmp/dev
