APP := target/Klone Space Program.app

.PHONY: app
app:
	cargo build --release --locked
	mkdir -p "$(APP)/Contents/MacOS"
	install -m 644 native/Info.plist "$(APP)/Contents/Info.plist"
	install -m 755 target/release/klone "$(APP)/Contents/MacOS/klone"
	codesign --force --sign - "$(APP)"
