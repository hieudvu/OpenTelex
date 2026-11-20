# OpenTelex
#
#   make b                  build universal Release, sign, notarize, staple, DMG  -> build/dist/
#   make b NOTARIZE=0       same, but skip notarization (local testing)
#   make dev                Debug build signed with Developer ID, then (re)launch it
#   make run                relaunch the last dev build
#   make project            regenerate macos/OpenTelex.xcodeproj from macos/project.yml
#   make icons              rebuild assets/app-icon/build (needs Xcode 26+, Chrome/Edge, Pillow)
#   make appcast VERSION=x  Sparkle appcast for build/dist/OpenTelex-x.dmg
#   make release VERSION=x  build + appcast + tag + GitHub release from this Mac
#   make win                Windows build (not wired yet)
#   make clean

SHELL := /bin/bash
DEV_DERIVED := build/dev
DEV_APP := $(DEV_DERIVED)/Build/Products/Debug/OpenTelex.app
NOTARIZE ?= 1

.PHONY: b dev run project icons appcast release win clean

project:
	cd macos && xcodegen generate --spec project.yml --quiet

b:
	@if [ "$(NOTARIZE)" = "0" ]; then scripts/build.sh --no-notarize; else scripts/build.sh; fi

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

win:
	@echo "Windows build is not wired yet (windows/OpenKey, built by .github/workflows/windows.yml)."; exit 1

clean:
	rm -rf build macos/OpenTelex.xcodeproj
