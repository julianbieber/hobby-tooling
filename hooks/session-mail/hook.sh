#!/usr/bin/env bash
# Hands the session its unread session mail when it starts, when it is prompted and when
# its turn ends, where unread mail blocks the stop. Prints nothing when there is none, or
# when hmail is not installed; never fails the event it runs on.

HMAIL=$(command -v hmail || echo "$HOME/.cargo/bin/hmail")
[ -x "$HMAIL" ] || exit 0
"$HMAIL" hook 2>/dev/null
exit 0
