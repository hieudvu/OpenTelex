# OpenTelex
#
#   make b                  build universal Release, sign, notarize, staple, DMG  -> build/dist/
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

.PHONY: b dev run project icons appcast release test clean

project:
	cd macos && xcodegen generate --spec project.yml --quiet

b:
	scripts/build.sh

dev: project
	xcodebuild -project macos/OpenTelex.xcodeproj -scheme OpenTelex -configuration Debug \
	  -derivedDataPath $(DEV_DERIVED) CODE_SIGNING_ALLOWED=NO build -quiet
	@# Sign with the real Developer ID so the Accessibility grant survives rebuilds.
	@source scripts/lib/signing-identity.sh && ID="$$(opentelex_signing_identity 0)" && \
	  codesign --force --deep --options runtime --sign "$$ID" \
	    --entitlements macos/OpenTelex/OpenTelex.entitlements "$(DEV_APP)"
	$(MAKE) run

run:
	-@pkill -x OpenTelex; sleep 0.5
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
