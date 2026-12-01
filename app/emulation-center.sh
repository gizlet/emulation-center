#!/bin/sh
# Emulation Center's entry script, run by `gizlet run` through the static
# bin/emulation-center. It shows the center; when the player opens an
# emulator there, the center writes open-request in its save folder and
# exits, and this script runs the emulator with `gizlet run` in a session of
# its own, then shows the center again once the emulator exits.
#
set -u

app_dir=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
save=${GIZLET_SAVE_DIR:-$app_dir/save}
request=$save/open-request
gizlet=${GIZLET_CLI:-gizlet}

# Gizlet runtime 1's runner, as the launcher's start script finds it.
runtime_runner() {
    readlink -e /run/gizlet-ota-runtime/bin/gizlet-run ||
        readlink -e /opt/gizlet/runtime/1-current/bin/gizlet-run ||
        printf '%s\n' /opt/gizlet/runtime/1/bin/gizlet-run
}

ui() {
    if [ -n "${EMULATION_CENTER_UI:-}" ]; then
        # Tests drive the center's logic without a display.
        "$EMULATION_CENTER_UI"
    else
        "$(runtime_runner)" "$app_dir/bin/emulation-center-ui"
    fi
}

session=
wait_session() {
    tries=0
    while pgrep -s "$session" >/dev/null 2>&1 && [ "$tries" -lt "$1" ]; do
        sleep 0.1
        tries=$((tries + 1))
    done
}

end_session() {
    [ -n "$session" ] || return 0
    pkill -TERM -s "$session" 2>/dev/null || :
    wait_session 15
    pkill -KILL -s "$session" 2>/dev/null || :
    wait_session 10
}
trap 'end_session; exit 143' TERM INT HUP

mkdir -p "$save"
while :; do
    rm -f "$request"
    ui
    status=$?
    [ -s "$request" ] || exit "$status"
    { IFS= read -r id && IFS= read -r games && { IFS= read -r focus || focus=0; }; } < "$request" || exit 1
    rm -f "$request"
    echo "Emulation Center: opening $id with $games"
    setsid "$gizlet" run "$id" --games "$games" &
    session=$!
    wait "$session"
    echo "Emulation Center: $id finished with status $?"
    end_session
    session=
    export EMULATION_CENTER_FOCUS="$focus"
done
