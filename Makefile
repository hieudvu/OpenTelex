# OpenTelex
#
#   make b                  build Release (arm64), sign, notarize, staple, DMG  -> build/dist/,
#                           then install it in /Applications and restart it (log: build/logs/)
#   make install            install the last Release build in /Applications and restart it
#   make dev                Debug build signed with Developer ID, then (re)launch it
#   make run                relaunch the last dev build
#   make project            regenerate macos/OpenTelex.xcodeproj from macos/project.yml
#   make icons              rebuild assets/app-icon/build (needs Xcode 26+, Chrome/Edge, Pillow)
#   make appcast VERSION=x  Sparkle appcast for build/dist/OpenTelex-x.dmg
#   make release VERSION=x  build + appcast + tag + GitHub release from this Mac
#   make test               engine tests + differential test against the legacy C++ engine
#   make clean

SHELL := /bin/bash
DEV_DERIVED := build/dev
DEV_APP := $(DEV_DERIVED)/Build/Products/Debug/OpenTelex.app
RELEASE_APP := build/release/Build/Products/Release/OpenTelex.app

.PHONY: b install dev run project icons appcast release test clean

project:
	cd macos && xcodegen generate --spec project.yml --quiet

# one progress line; the whole run in build/logs/make-b-latest.log (VERBOSE=1: step lines)
# (on CI, where release.yml runs it: everything printed, nothing installed)
b:
	@scripts/make-b.sh

# quits any OpenTelex (dev or installed), replaces /Applications/OpenTelex.app, opens it
install:
	@test -d "$(RELEASE_APP)" || { echo "no Release build: run make b"; exit 1; }
	-@pkill -x OpenTelex; for i in {1..40}; do pgrep -x OpenTelex >/dev/null || break; sleep 0.1; done
	rm -rf /Applications/OpenTelex.app
	ditto "$(RELEASE_APP)" /Applications/OpenTelex.app
	open /Applications/OpenTelex.app
	@echo "✅ installed → /Applications/OpenTelex.app"

dev: project
	xcodebuild -project macos/OpenTelex.xcodeproj -scheme OpenTelex -configuration Debug \
	  -derivedDataPath $(DEV_DERIVED) CODE_SIGNING_ALLOWED=NO build -quiet \
	  GCC_PREPROCESSOR_DEFINITIONS='$$(inherited) OPENTELEX_DEVTOOLS=1' \
	  SWIFT_ACTIVE_COMPILATION_CONDITIONS='$$(inherited) OPENTELEX_DEVTOOLS' # key log, as make b
	@# Sign with the real Developer ID so the Accessibility grant survives rebuilds.
	@source scripts/lib/signing-identity.sh && ID="$$(opentelex_signing_identity 0)" && \
	  codesign --force --deep --options runtime --sign "$$ID" \
	    --entitlements macos/OpenTelex/OpenTelex.entitlements "$(DEV_APP)"
	$(MAKE) run

run:
	-@pkill -x OpenTelex; for i in {1..40}; do pgrep -x OpenTelex >/dev/null || break; sleep 0.1; done
	open "$(DEV_APP)"

icons:
	scripts/build-app-icons.sh

appcast:
	@test -n "$(VERSION)" || { echo "usage: make appcast VERSION=3.0.1"; exit 1; }
	scripts/appcast.sh --version "$(VERSION)"

release:
	@test -n "$(VERSION)" || { echo "usage: make release VERSION=3.0.1"; exit 1; }
	scripts/release.sh "$(VERSION)"

test:
	cd engine && cargo test --release
	engine/tests/differential.sh

clean:
	rm -rf build macos/OpenTelex.xcodeproj
