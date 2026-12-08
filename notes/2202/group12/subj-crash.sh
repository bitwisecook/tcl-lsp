#!/bin/sh
# Subject wrapper: the real tclvm answers the version probe; every generated
# program is replaced by a process that C Tcl 9.0.5 terminates with SIGSEGV.
for last; do :; done
if [ "$(cat "$last")" = 'puts [info patchlevel]' ]; then
  exec /home/user/baseline-79857da2/tclvm "$@"
fi
exec tclsh9.0 /tmp/claude-0/s/237223846765/scratchpad/2202/crash.tcl
