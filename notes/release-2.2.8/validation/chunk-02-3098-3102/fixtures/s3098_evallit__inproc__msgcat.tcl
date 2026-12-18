package require msgcat
namespace import ::msgcat::*
proc Make {} {eval {set ::absent 1}}
proc run {} {Make; puts $absent}
run
