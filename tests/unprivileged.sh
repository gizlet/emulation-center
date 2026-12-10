#!/bin/sh
# The center on a Gizlet OS that runs apps as their own users. Without root
# it installs and updates emulators by asking the system with
# `gizlet store install` and `gizlet store upgrade`. A stand-in `gizlet`
# answers as that system does for an app: it records each command, installs
# only from the Store, and can refuse a request or defer it to the Home
# screen (exit status 75). Run as root (tests/e2e.sh does), it runs the
# center's steps as nobody; otherwise as the current user.
#
#   tests/unprivileged.sh target/release/examples/unprivileged
set -eu

here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
flow=$(realpath "$1")
work=$(mktemp -d)
server=
cleanup() {
    [ -z "$server" ] || kill "$server" 2>/dev/null || :
    rm -rf "$work"
}
trap cleanup EXIT
chmod 0755 "$work"
mkdir "$work/store" "$work/state" "$work/save"
install -m 0755 "$flow" "$work/unprivileged"
: > "$work/state/installed"

cat > "$work/gizlet" <<'EOF'
#!/bin/sh
# A stand-in for gizlet as an app's commands reach the system. STUB_STATE
# holds what is installed, what came from the Store, how to answer and, in
# dev-<name>, the release on the dev channel the player chose for a gizlet;
# STUB_STORE the fixture Store's stable answers; STUB_SITE its address.
state=$STUB_STATE
printf '%s\n' "$*" >> "$state/calls"
offer() {
    if [ -s "$state/dev-$1" ]; then
        cat "$state/dev-$1"
    else
        python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["version"])' "$STUB_STORE/gizlet__$1.json"
    fi
}
case "$*" in
    target) echo 'aarch64-unknown-linux-gnu lite' ;;
    'network site') echo "$STUB_SITE" ;;
    list) cat "$state/installed" ;;
    'store updates')
        found=
        while IFS='	' read -r id version name; do
            grep -qx "$id" "$state/origins" 2>/dev/null || continue
            latest=$(offer "${id#io.gizlet.}")
            [ "$latest" = "$version" ] && continue
            printf '%s\t%s -> %s\t%s\n' "$id" "$version" "$latest" "$name"
            found=1
        done < "$state/installed"
        [ -n "$found" ] || echo 'everything from the Store is up to date'
        ;;
    'store install github.com/gizlet/'* | 'store upgrade io.gizlet.'*)
        case $(cat "$state/answer") in
            defer)
                echo 'gizlet: the install waits for confirmation in the Launcher' >&2
                exit 75 ;;
            refuse)
                echo "gizlet: $1 $2 is not allowed in kids mode" >&2
                exit 1 ;;
        esac
        name=${3##*/}
        name=${name#io.gizlet.}
        id=io.gizlet.$name
        if [ "$2" = upgrade ] && ! grep -qx "$id" "$state/origins" 2>/dev/null; then
            echo "gizlet: $id has no update from the Store" >&2
            exit 1
        fi
        version=$(offer "$name")
        printf '\rdownloading 50%%' >&2
        sleep 1
        printf '\rinstalling          \n' >&2
        { grep -v "^$id	" "$state/installed" || :; printf '%s\t%s\t%s\n' "$id" "$version" "$name"; } > "$state/installed.new"
        mv "$state/installed.new" "$state/installed"
        grep -qx "$id" "$state/origins" 2>/dev/null || echo "$id" >> "$state/origins"
        echo "installed $id $version ($name) from github.com/gizlet/$name"
        ;;
    *)
        echo "gizlet: $1 is not allowed for apps" >&2
        exit 1 ;;
esac
EOF
chmod 0755 "$work/gizlet"

port=19$(( $$ % 900 + 100 ))
python3 "$here/fixture_store.py" "$work/store" "$port" &
server=$!
sleep 1

unset GIZLET_STORE_API
export GIZLET_CLI="$work/gizlet" GIZLET_SAVE_DIR="$work/save" GIZLET_LANG=en
export STUB_STATE="$work/state" STUB_STORE="$work/store" STUB_SITE="http://127.0.0.1:$port"
export FLOW_STUB="$work/state" FLOW_STORE="$work/store"
if [ "$(id -u)" -eq 0 ]; then
    chown -R 65534:65534 "$work/store" "$work/state" "$work/save"
    setpriv --reuid=65534 --regid=65534 --clear-groups -- "$work/unprivileged"
else
    "$work/unprivileged"
fi
cat "$work/state/calls"
