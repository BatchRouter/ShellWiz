# Runs as administrator. Arguments: the root (empty on a real system), what to
# do, and what it needs:
#   save <lines> <blocks> <key file> <where it goes> [<file> <had> <old> <has> <new>]...
#   ppa <ppa:owner/name>
#   undo
# "lines" and "blocks" hold only the sources to try, in either way of writing.
#
# Nothing changes before the changed sources alone could be read, with lists of
# their own. What was there before is kept for one undo.
set -eu
umask 022
root=$1 what=$2
shift 2
apt=$root/etc/apt
kept=$root/var/backups/shellwiz-sources
work=$(mktemp -d)
chmod 755 "$work"
added_key= done=
tidy() {
    if [ -z "$done" ] && [ -n "$added_key" ]; then rm -f -- "$added_key"; fi
    rm -rf -- "$work" "$kept.new"
}
trap tidy EXIT
trap 'exit 1' HUP INT TERM

changed() {
    echo "changed just now" >&2
    exit 3
}
inside() {
    case $1 in
        /etc/apt/*..*) exit 2 ;;
        /etc/apt/*) ;;
        *) exit 2 ;;
    esac
}

# Reads only the sources in this file, into a folder that is thrown away.
try() {
    mkdir -p "$work/lists/partial"
    if ! said=$(apt-get update --error-on=any \
        -o Dir::Etc::sourcelist="$1" -o Dir::Etc::sourceparts=- \
        -o Dir::State::lists="$work/lists" -o Dir::Cache::pkgcache= \
        -o Dir::Cache::srcpkgcache= -o APT::Get::List-Cleanup=0 2>&1); then
        printf '%s\n' "$said" | grep -E '^(E|W|Err):|NO_PUBKEY|^  ' | tail -n 12 >&2
        exit 4
    fi
}

# Notes a file as it is now, under the next number.
number=0
keep() {
    number=$((number + 1))
    if [ -e "$root$1" ]; then
        cp -p -- "$root$1" "$kept.new/$number"
        printf '%s yes %s\n' "$number" "$1" >>"$kept.new/files"
    else
        printf '%s no %s\n' "$number" "$1" >>"$kept.new/files"
    fi
}
# Notes how the change left them, so that undo sees later changes.
after() {
    while read -r n had path; do
        if [ -e "$root$path" ]; then cp -p -- "$root$path" "$kept.new/$n.after"; fi
    done <"$kept.new/files"
}
start_copy() {
    mkdir -p "$root/var/backups"
    rm -rf -- "$kept.new"
    mkdir -- "$kept.new"
    : >"$kept.new/files"
}
finish_copy() {
    after
    rm -rf -- "$kept"
    mv -- "$kept.new" "$kept"
    sync
}

case $what in
save)
    lines=$1 blocks=$2 key=$3 keyto=$4
    shift 4
    count=$#
    while [ $count -gt 0 ]; do
        inside "$1"
        if [ "$2" = yes ]; then
            printf %s "$3" | cmp -s - "$root$1" || changed
        else
            [ ! -e "$root$1" ] || changed
        fi
        set -- "$@" "$1" "$2" "$3" "$4" "$5"
        shift 5
        count=$((count - 5))
    done
    if [ -n "$key" ]; then
        inside "$keyto"
        [ ! -e "$root$keyto" ] || changed
        mkdir -p "$root${keyto%/*}"
        added_key=$root$keyto
        # With the rights of who chose it, so nothing else ends up there.
        if [ -n "${PKEXEC_UID:-}" ]; then
            setpriv --reuid="$PKEXEC_UID" --clear-groups cat -- "$key" >"$added_key"
        else
            cat -- "$key" >"$added_key"
        fi
        chmod 644 "$added_key"
    fi
    # An address can hold a password, so only the administrator reads these.
    if [ -n "$lines" ]; then
        (umask 077; printf %s "$lines" >"$work/check.list")
        try "$work/check.list"
    fi
    if [ -n "$blocks" ]; then
        (umask 077; printf %s "$blocks" >"$work/check.sources")
        try "$work/check.sources"
    fi
    start_copy
    count=$#
    n=$count
    while [ $n -gt 0 ]; do
        keep "$1"
        set -- "$@" "$1" "$2" "$3" "$4" "$5"
        shift 5
        n=$((n - 5))
    done
    if [ -n "$key" ]; then
        number=$((number + 1))
        printf '%s no %s\n' "$number" "$keyto" >>"$kept.new/files"
    fi
    # All are written beside the old ones first, then they take their places.
    n=$count
    while [ $n -gt 0 ]; do
        if [ "$4" = yes ]; then
            printf %s "$5" >"$root$1.new-sources"
            if [ -e "$root$1" ]; then
                chmod --reference="$root$1" -- "$root$1.new-sources"
            fi
        fi
        set -- "$@" "$1" "$2" "$3" "$4" "$5"
        shift 5
        n=$((n - 5))
    done
    n=$count
    while [ $n -gt 0 ]; do
        if [ "$4" = yes ]; then
            mv -f -- "$root$1.new-sources" "$root$1"
        else
            rm -f -- "$root$1"
        fi
        shift 5
        n=$((n - 5))
    done
    done=1
    finish_copy
    ;;
ppa)
    name=$1
    mkdir -p "$apt/sources.list.d" "$apt/keyrings" "$apt/trusted.gpg.d" "$work/old"
    for folder in sources.list.d keyrings trusted.gpg.d; do
        cp -a -- "$apt/$folder" "$work/old/$folder"
    done
    # What is new or different, as paths from the root.
    differences() {
        for folder in sources.list.d keyrings trusted.gpg.d; do
            for file in "$apt/$folder"/*; do
                [ -f "$file" ] || continue
                cmp -s -- "$file" "$work/old/$folder/${file##*/}" ||
                    printf '/etc/apt/%s/%s\n' "$folder" "${file##*/}"
            done
        done
    }
    back() {
        differences | while read -r path; do
            old=$work/old/${path#/etc/apt/}
            if [ -e "$old" ]; then cp -p -- "$old" "$root$path"; else rm -f -- "$root$path"; fi
        done
    }
    # One that can also search for updates is told not to.
    quiet=
    if add-apt-repository --help 2>&1 | grep -q -- --no-update; then quiet=--no-update; fi
    said=$(add-apt-repository -y $quiet "$name" 2>&1) || true
    new=$(differences)
    sources=$(printf '%s\n' "$new" | grep -E '\.(list|sources)$' || true)
    if [ -z "$sources" ]; then
        back
        printf '%s\n' "$said" | tail -n 4 >&2
        exit 4
    fi
    trap 'back; tidy' EXIT
    for path in $sources; do
        try "$root$path"
    done
    trap tidy EXIT
    start_copy
    for path in $new; do
        number=$((number + 1))
        old=$work/old/${path#/etc/apt/}
        if [ -e "$old" ]; then
            cp -p -- "$old" "$kept.new/$number"
            printf '%s yes %s\n' "$number" "$path" >>"$kept.new/files"
        else
            printf '%s no %s\n' "$number" "$path" >>"$kept.new/files"
        fi
    done
    done=1
    finish_copy
    ;;
undo)
    [ -f "$kept/files" ] || changed
    while read -r n had path; do
        inside "$path"
        if [ -e "$kept/$n.after" ]; then
            cmp -s -- "$kept/$n.after" "$root$path" || changed
        fi
    done <"$kept/files"
    while read -r n had path; do
        if [ "$had" = yes ]; then
            cp -p -- "$kept/$n" "$root$path.new-sources"
            mv -f -- "$root$path.new-sources" "$root$path"
        else
            rm -f -- "$root$path"
        fi
    done <"$kept/files"
    rm -rf -- "$kept"
    sync
    ;;
esac
