//! The helper that replaces an app once it has quit.

/// Asks the script to start the app again.
pub(crate) const RELAUNCH: &str = "relaunch";

/// The update is moved into a recorded folder beside the app, so a failed move leaves the app
/// alone. Where supported, an atomic exchange replaces the app with no missing-app window;
/// otherwise the app is set aside there and the record allows safe recovery after interruption.
/// Only the app that was running is deleted or started again.
/// Arguments: pid, target, staged, platform, a bundle's executable, the target's inode and
/// checksums, aside folder, swap record file, swap id, relaunch or empty, then flags. Standard
/// input holds the target open, so its inode isn't reused.
pub(crate) const SWAP_SCRIPT: &str = r#"pid=$1 target=$2 staged=$3 platform=$4 executable=$5 installed=$6 seen=$7 aside=$8 record=$9 swap_id=${10} relaunch=${11}
shift 11
is_app() {
    case $platform in
    linux) [ -f "$1" ] && ! [ -L "$1" ] ;;
    *) [ -f "$1/Contents/Info.plist" ] && [ -f "$1/$executable" ] ;;
    esac
}
contents() {
    case $platform in
    linux) cksum <"$1" ;;
    *) cksum <"$1/Contents/Info.plist" && cksum <"$1/$executable" ;;
    esac
}
inode() { ls -di "$1" | { read -r number _; echo "$number"; }; }
# A relative link to a bundle stops resolving once it is set aside.
is_same() {
    [ "$(inode "$1")" = "$installed" ] || return 1
    if [ -L "$1" ]; then [ -n "$link" ] && [ "$(readlink "$1")" = "$link" ]
    else [ -z "$link" ] && is_app "$1"
    fi
}
matches_seen() {
    is_same "$1" || return 1
    [ -n "$link" ] || [ "$(contents "$1")" = "$seen" ]
}
is_free() { ! [ -e "$target" ] && ! [ -L "$target" ]; }
restore() { is_free && mv "$old" "$target"; }
clear_record() {
    [ -n "$record" ] && [ -n "$swap_id" ] && grep -Fq "\"swap_id\": \"$swap_id\"" "$record" 2>/dev/null && rm -f "$record"
}
clean() {
    [ -z "$copied" ] || mv "$new" "$staged"
    if [ ! -e "$old" ] && [ ! -L "$old" ]; then
        clear_record
    fi
    rm -f "$aside/pid"
    rmdir "$aside" 2>/dev/null || true
}
# Bundles can hold read-only folders. find doesn't follow links.
discard() {
    clear_record
    rm -rf "$aside" 2>/dev/null || {
        find "$aside" -type d -exec chmod u+rwx {} \;
        rm -rf "$aside"
    }
}
exchange() { mv -T --exchange -- "$1" "$2" 2>/dev/null; }

is_app "$target" || { clear_record; exit 1; }
link=
[ ! -L "$target" ] || link=$(readlink "$target")
is_same "$target" || { clear_record; exit 1; }
while kill -0 "$pid" 2>/dev/null; do sleep 0.2; done
mkdir -m 0700 "$aside" || { clear_record; exit 1; }
printf '%s\n' "$$" > "$aside/pid"
old=$aside/app new=$aside/new copied=yes
if ! mv "$staged" "$new"; then
    copied=
    rm -rf "$new"
fi
if ! is_same "$target" || [ "$(contents "$target")" != "$seen" ]; then
    clean
    exit 1
fi
if [ -z "$copied" ]; then
    clean
elif exchange "$new" "$target"; then
    if matches_seen "$new"; then
        discard
    elif exchange "$target" "$new"; then
        clean
        exit 1
    else
        rm -f "$aside/pid"
        exit 1
    fi
elif ! mv "$target" "$old"; then
    clean
    exit 1
elif ! matches_seen "$old"; then
    restore
    clean
    exit 1
elif is_free && mv "$new" "$target"; then
    discard
else
    restore || { clean; exit 1; }
    clean
fi
[ -n "$relaunch" ] || exit 0
exec </dev/null
case $platform in
darwin)
    # Without -n, open may activate the app that just quit and start nothing.
    [ $# -eq 0 ] || set -- --args "$@"
    open -n "$target" "$@"
    ;;
linux) nohup "$target" "$@" >/dev/null 2>&1 & ;;
esac
"#;
