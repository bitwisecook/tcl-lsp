package require msgcat
namespace import ::msgcat::*
proc Impl {} {set ::absent 1}
interp alias {} Make {} Impl
proc run {} {Make; puts $absent}
run
