# A made-up computer with sources of its own. Nothing real is read or written.
R=/tmp/sources-root
mkdir -p $R/etc/apt/sources.list.d $R/etc/apt/keyrings $R/etc/apt/trusted.gpg.d $R/usr/bin $R/usr/share/python-apt/templates $R/usr/share/zoneinfo $R/home
touch $R/usr/bin/apt-get $R/usr/bin/add-apt-repository $R/etc/apt/trusted.gpg.d/system.gpg $R/etc/apt/keyrings/editor.asc
printf 'ID=linuxmint\nID_LIKE="ubuntu debian"\n' > $R/etc/os-release
printf '%s\n' '# Written by the system.' \
    'deb http://packages.linuxmint.com name main upstream import backport' '' \
    'deb http://archive.ubuntu.com/ubuntu base main restricted universe' \
    'deb http://archive.ubuntu.com/ubuntu base-updates main restricted universe' '' \
    'deb http://security.ubuntu.com/ubuntu/ base-security main' > $R/etc/apt/sources.list.d/official-package-repositories.list
printf '%s\n' 'X-Repolib-Name: Example Editor' 'Types: deb' 'URIs: https://editor.example.org/apt' 'Suites: stable' 'Components: main' 'Signed-By: /etc/apt/keyrings/editor.asc' > $R/etc/apt/sources.list.d/editor.sources
echo 'deb [signed-by=/etc/apt/keyrings/lost.gpg] https://games.example.org/apt stable main' > $R/etc/apt/sources.list.d/example-games.list
printf '%s\n' '#LOC:SE' 'https://fast.example.org/ubuntu/' 'https://near.example.org/ubuntu/' 'https://quick.example.org/ubuntu/' 'https://steady.example.org/ubuntu/' 'https://slow.example.org/ubuntu/' 'https://silent.example.org/ubuntu/' > $R/usr/share/python-apt/templates/Ubuntu.mirrors
printf -- '-----BEGIN PGP PUBLIC KEY BLOCK-----\n' > $R/home/example.asc
export SHELLWIZ_SOURCES_ROOT=$R PATH=$T/bin-sources:$PATH LANG=sv_SE.UTF-8
: > "$T/refuse"
# What the made-up computer has written down.
files() { { for f in /tmp/sources-root/etc/apt/sources.list.d/*; do echo "== ${f##*/}"; grep -v '^#' "$f"; done; ls /tmp/sources-root/etc/apt/keyrings | tr '\n' ' '; echo; } >> "$CALLS"; }
