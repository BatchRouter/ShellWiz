# Check every download against the version in the page metadata.
set -eu
page="$SITE/index.html"
version=$(sed -n 's/.*"softwareVersion": "\([0-9.]*\)".*/\1/p' "$page")
test -n "$version"
base="https://github.com/BatchRouter/ShellWiz/releases/download/v$version"
for file in \
    ShellWiz-Setup.ewz \
    ShellWiz-windows-x64.zip \
    shellwiz-linux-x64.deb \
    shellwiz-linux-x64.rpm \
    shellwiz-linux-x64.pkg.tar.zst \
    SHA256SUMS
do
    grep -Fq "$base/$file" "$page" || { echo "Missing download for $file at v$version" >&2; exit 1; }
done
