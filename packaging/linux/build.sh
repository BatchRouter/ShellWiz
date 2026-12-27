#!/bin/sh
# Builds the whole Linux desktop and leaves the DEB, RPM and Arch package in dist. BuildWiz runs this.
set -eu
cd "$(dirname "$0")/../.."
cargo build --release --locked
(cd window-manager && cargo build --release --locked)
packaging/linux/loginwiz.sh target/loginwiz
(cd target/loginwiz && cargo build --release --locked)
packaging/linux/deb.sh target/release/shellwiz package \
    window-manager/target/release/wiz-windows target/loginwiz
dpkg-deb --contents package/*.deb
mv package/*.deb dist/shellwiz-linux-x64.deb
packaging/linux/others.sh dist/shellwiz-linux-x64.deb dist
