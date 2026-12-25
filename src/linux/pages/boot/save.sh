# Runs as administrator. Arguments: the root (empty on a real system), what the
# settings held and what they shall hold, the values that must then count, the
# id of the chosen entry if there is one, and "yes" when entries may be lost.
#
# The computer reads only grub.cfg when it starts. That file is made anew
# beside the old one, looked over, and then takes its place in one step.
set -eu
umask 077
root=$1 old=$2 new=$3 wanted=$4 chosen=$5 fewer=$6
file=$(readlink -f -- "$root/etc/default/grub")
if ! printf %s "$old" | cmp -s - "$file"; then
    echo "Something else changed these settings just now. Nothing was saved." >&2
    exit 3
fi
menu=
for each in "$root/boot/grub" "$root/boot/grub2"; do
    if [ -z "$menu" ] && [ -f "$each/grub.cfg" ]; then menu=$each/grub.cfg; fi
done
make=$(command -v grub-mkconfig || command -v grub2-mkconfig)
check=$(command -v grub-script-check || command -v grub2-script-check)
kept= draft= next=
back() {
    if [ -n "$kept" ]; then mv -f -- "$kept" "$file"; fi
    if [ -n "$draft" ]; then rm -f -- "$draft"; fi
    if [ -n "$next" ]; then rm -f -- "$next" "$next.new"; fi
}
trap back EXIT
trap 'exit 1' HUP INT TERM
fail() {
    echo "$1 Nothing was saved." >&2
    exit 4
}
like() {
    chmod --reference="$1" -- "$2"
    chown --reference="$1" -- "$2"
}

draft=$(mktemp "$file.XXXXXX")
printf %s "$new" >"$draft"
like "$file" "$draft"
copy=$(mktemp "$file.XXXXXX")
cp -p -- "$file" "$copy"
kept=$copy
mv -f -- "$draft" "$file"
draft=

now=$(
    set +eu
    . "$file" >/dev/null
    for each in "$root"/etc/default/grub.d/*.cfg; do
        if [ -e "$each" ]; then . "$each" >/dev/null; fi
    done
    printf '%s|%s|%s|%s' "$GRUB_TIMEOUT_STYLE" "$GRUB_TIMEOUT" "$GRUB_DEFAULT" "$GRUB_SAVEDEFAULT"
)
[ "$now" = "$wanted" ] || fail "Another file in /etc/default/grub.d decides this."

next=$(mktemp "${menu%/*}/.list.XXXXXX")
if [ -r "$root/etc/default/locale" ]; then
    # The names in the list are in the language of the system.
    . "$root/etc/default/locale"
    export LANG="${LANG:-C.UTF-8}" LANGUAGE="${LANGUAGE:-}"
fi
if ! said=$("$make" -o "$next" 2>&1); then
    printf '%s\n' "$said" | tail -n 3 >&2
    fail "The new list could not be made."
fi
"$check" "$next" || fail "The new list has a mistake."

starts=
for kernel in $(sed -n 's/^[[:space:]]*linux\(16\|efi\)\{0,1\}[[:space:]]\{1,\}\([^[:space:]]*\).*/\2/p' "$next"); do
    if [ -s "$root/boot/${kernel##*/}" ]; then starts=1; fi
done
if grep -q '^[[:space:]]*blscfg' "$next"; then
    for each in "$root"/boot/loader/entries/*.conf; do
        if [ -s "$each" ]; then starts=1; fi
    done
fi
[ -n "$starts" ] || fail "The new list could not start this system."
rest=$chosen
while [ -n "$rest" ]; do
    grep -qF -- "'${rest%%>*}'" "$next" || fail "The chosen system is not in the new list."
    case $rest in *">"*) rest=${rest#*>} ;; *) rest= ;; esac
done
if [ "$fewer" != yes ]; then
    lost=$(
        sed -n "s/^[[:space:]]*\(menuentry\|submenu\) .*menuentry_id_option '\([^']*\)'.*/\2/p" "$menu" |
            while read -r id; do
                grep -qF -- "'$id'" "$next" || grep -F -m 1 -- "'$id'" "$menu"
            done
    )
    if [ -n "$lost" ]; then
        printf 'lost\n%s\n' "$lost"
        exit 0
    fi
fi

like "$menu" "$next"
sync
mv -f -- "$next" "$menu"
next= kept=
rm -f -- "$copy"
sync
