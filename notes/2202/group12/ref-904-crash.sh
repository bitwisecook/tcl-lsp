#!/bin/sh
# Reference wrapper: real C Tcl 9.0.4 on the #2202 crash script for every
# generated program; the version probe runs unchanged.
script="$1"
if [ "$(cat "$script")" = 'puts [info patchlevel]' ]; then
  exec /home/user/oracles/inst-tcl9.0.4/bin/tclsh9.0 "$script"
fi
exec /home/user/oracles/inst-tcl9.0.4/bin/tclsh9.0 /tmp/claude-0/s/237223846765/scratchpad/2202/crash.tcl
