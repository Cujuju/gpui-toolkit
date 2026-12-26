//! The helper that replaces an app once it has quit.

/// Asks the script to start the app again.
pub(crate) const RELAUNCH: &str = "relaunch";

/// The update is copied into a new folder beside the app, so a failed copy leaves the app alone. The
/// app is then set aside there. Only the app that was running is deleted or started again.
/// Arguments: pid, target, staged, platform, a bundle's executable, the target's inode and checksums,
/// relaunch or empty, then flags. Standard input holds the target open, so its inode isn't reused.
pub(crate) const SWAP_SCRIPT: &str = r#"pid=$1 target=$2 staged=$3 platform=$4 executable=$5 installed=$6 seen=$7 relaunch=$8
shift 8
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
is_free() { ! [ -e "$target" ] && ! [ -L "$target" ]; }
restore() { is_free && mv "$old" "$target"; }
clean() {
    [ -z "$copied" ] || mv "$new" "$staged"
    rmdir "$aside"
}
# Bundles can hold read-only folders. find doesn't follow links.
discard() {
    rm -rf "$aside" 2>/dev/null && return
    find "$aside" -type d -exec chmod u+rwx {} \;
    rm -rf "$aside"
}

is_app "$target" || exit 1
link=
[ ! -L "$target" ] || link=$(readlink "$target")
is_same "$target" || exit 1
while kill -0 "$pid" 2>/dev/null; do sleep 0.2; done
aside=$(mktemp -d "$target.old.XXXXXX") || exit 1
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
elif ! mv "$target" "$old"; then
    clean
    exit 1
elif ! is_same "$old"; then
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
