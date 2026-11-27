#!/bin/sh
# Unpacks every package at LIBRARY/_originals/NAME/*.unitypackage that LIBRARY/packs does not hold yet, then indexes.
#   import.sh           one pass
#   import.sh --watch   a pass every EVERY seconds
# LIBRARY: the library's folder. AFK_HOME: afk's home; its import.skip names packs to leave alone, one a line.
# A package is taken once its size and time have held for SETTLE seconds. One that fails is said once and not tried
# again until the file changes. A pack already unpacked is never replaced.
set -u
: "${LIBRARY:?the folder of the library}" "${AFK_HOME:?the home of afk}"
AFK=${AFK:-afk}
SETTLE=${SETTLE:-60}
EVERY=${EVERY:-300}
export AFK_HOME
mkdir -p "$AFK_HOME" || exit 1
skip=$AFK_HOME/import.skip
failed=$AFK_HOME/import.failed
# there while something unpacked is not in the index yet, so a stopped run is finished by the next
dirty=$AFK_HOME/import.dirty

say() { echo "$(date '+%F %T') $*"; }
# the size and time of a file, by GNU and busybox stat or by BSD's
stamp() { stat -c '%s %Y' "$1" 2>/dev/null || stat -f '%z %m' "$1" 2>/dev/null; }
name_of() { basename "$(dirname "$1")"; }
# said once: a line of the file's size, time and path
give_up() { printf '%s %s\n' "$1" "$2" >> "$failed"; }

pass() {
	bad=0
	list=$(mktemp) || return 1
	for pkg in "$LIBRARY"/_originals/*/*.unitypackage; do
		[ -f "$pkg" ] || continue
		name=$(name_of "$pkg")
		grep -qxF -- "$name" "$skip" 2>/dev/null && continue
		mark=$LIBRARY/packs/$name/.afk-package
		[ -f "$mark" ] && [ "$(cat "$mark")" = "$(basename "$pkg")" ] && continue
		now=$(stamp "$pkg") || continue
		grep -qxF -- "$now $pkg" "$failed" 2>/dev/null && continue
		echo "$now $pkg" >> "$list"
	done
	[ -s "$list" ] && sleep "$SETTLE"
	while read -r size time pkg; do
		name=$(name_of "$pkg")
		if [ "$(stamp "$pkg")" != "$size $time" ]; then
			say "still arriving: $pkg"
		elif [ -e "$LIBRARY/packs/$name" ]; then
			say "packs/$name is there from another file, so $pkg is left alone (afk add --force replaces it)"
			give_up "$size $time" "$pkg"
		else
			say "unpacking $pkg"
			had=
			[ -e "$dirty" ] && had=1
			: > "$dirty"
			if ! "$AFK" add "$pkg" --name "$name" --into "$LIBRARY/packs" < /dev/null; then
				# nothing was unpacked, so this one leaves the index as it was
				[ -n "$had" ] || rm -f "$dirty"
				say "failed: $pkg (tried again when the file changes)"
				give_up "$size $time" "$pkg"
				bad=1
			fi
		fi
	done < "$list"
	rm -f "$list"
	if [ -e "$dirty" ]; then
		say "indexing"
		if "$AFK" index < /dev/null; then
			rm -f "$dirty"
			say "indexed"
		else
			say "the index failed; tried again next pass"
			bad=1
		fi
	fi
	return $bad
}

if [ "${1:-}" = --watch ]; then
	say "watching $LIBRARY/_originals every $EVERY s"
	for left in "$LIBRARY"/packs/.afk-unpack-*; do
		[ -e "$left" ] && say "left by a stopped unpack, safe to delete if none is running: $left"
	done
	while :; do
		pass
		sleep "$EVERY"
	done
else
	pass
fi
