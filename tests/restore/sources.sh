#!/bin/bash
# Changes the sources of this computer with the real apt. For throwaway computers only.
set -u
[ -n "${GITHUB_ACTIONS:-}" ] || { echo "This changes /etc/apt, so it only runs on GitHub."; exit 1; }
script=$(cat "$(dirname "$0")/../../src/linux/pages/sources/save.sh")
admin() { sudo /bin/sh -c "$script" sources "" "$@"; }
check() { if eval "$2"; then echo "OK     $1"; else echo "NOT OK $1"; bad=1; fi; }
bad=0 parts=/etc/apt/sources.list.d
before=$(find /etc/apt -type f -exec sha256sum {} + | sort)
same() { [ "$(find /etc/apt -type f -exec sha256sum {} + | sort)" = "$before" ]; }

echo "== an address without this version"
line="deb http://archive.ubuntu.com/ubuntu nosuchname main"
admin save "$line" "" "" "" $parts/wiz.list no "" yes "$line"; code=$?
check "refused ($code)" "[ $code = 4 ]"
check "nothing changed" same

echo "== without its key"
line="deb https://download.docker.com/linux/ubuntu noble stable"
admin save "$line" "" "" "" $parts/wiz.list no "" yes "$line"; code=$?
check "refused ($code)" "[ $code = 4 ]"
check "nothing changed" same

echo "== with its key"
folder=$(mktemp -d); curl -fsSLo "$folder/docker.asc" https://download.docker.com/linux/ubuntu/gpg
line="deb [signed-by=/etc/apt/keyrings/wiz.asc] https://download.docker.com/linux/ubuntu noble stable"
sudo PKEXEC_UID=$(id -u) /bin/sh -c "$script" sources "" save "$line" "" "$folder/docker.asc" /etc/apt/keyrings/wiz.asc $parts/wiz.list no "" yes "$line"; code=$?
check "added ($code)" "[ $code = 0 ]"
check "the file is there" "grep -q docker $parts/wiz.list"
check "everybody can read the key" "[ -r /etc/apt/keyrings/wiz.asc ]"
check "apt finds its apps" "sudo apt-get update -q >/dev/null 2>&1; apt-cache policy docker-ce | grep -q 'download.docker.com'"
admin undo; code=$?
check "undone ($code)" "[ $code = 0 ]"
check "as before" same

echo "== a key that only the administrator can read"
line="deb [signed-by=/etc/apt/keyrings/secret.asc] https://download.docker.com/linux/ubuntu noble stable"
sudo PKEXEC_UID=$(id -u) /bin/sh -c "$script" sources "" save "$line" "" /etc/shadow /etc/apt/keyrings/secret.asc $parts/wiz.list no "" yes "$line"; code=$?
check "refused ($code)" "[ $code != 0 ]"
check "as before" same

echo "== a source of Launchpad"
admin ppa ppa:git-core/ppa; code=$?
check "added ($code)" "[ $code = 0 ]"
check "the file is there" "ls $parts | grep -q git-core"
admin undo; code=$?
check "undone ($code)" "[ $code = 0 ]"
check "as before" same
admin ppa ppa:nobody-at-all-wiz/none; code=$?
check "an unknown one is refused ($code)" "[ $code = 4 ]"
check "as before" same

echo "== another server for the system"
file=$parts/ubuntu.sources; old=$(cat $file; echo x); old=${old%x}
new=$(printf %s "$old" | sed 's#^URIs: .*archive.ubuntu.com.*#URIs: http://us.archive.ubuntu.com/ubuntu/#; s#^URIs: mirror+file.*#URIs: http://us.archive.ubuntu.com/ubuntu/#'; echo x); new=${new%x}
admin save "" "$new" "" "" $file yes "$old" yes "$new"; code=$?
check "moved ($code)" "[ $code = 0 ]"
check "the new server is there" "grep -q us.archive $file"
check "apt works" "sudo apt-get update -q >/dev/null 2>&1"
echo "# something else" | sudo tee -a $file >/dev/null
admin undo; code=$?
check "a later change is not thrown away ($code)" "[ $code = 3 ]"
printf %s "$new" | sudo tee $file >/dev/null
admin undo; code=$?
check "undone ($code)" "[ $code = 0 ]"
check "as before" same
exit $bad
