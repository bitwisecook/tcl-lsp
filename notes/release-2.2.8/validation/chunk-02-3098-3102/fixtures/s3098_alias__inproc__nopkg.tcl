catch {package require nosuchpkg3112}
proc Impl {} {set ::absent 1}
interp alias {} Make {} Impl
proc run {} {Make; puts $absent}
run
