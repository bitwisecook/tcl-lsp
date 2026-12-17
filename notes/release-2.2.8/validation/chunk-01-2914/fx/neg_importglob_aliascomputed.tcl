namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Impl {args} {uplevel 1 {set absent 1}}
set t Impl
interp alias {} Make {} $t
proc run {} {Make new; puts $absent}
run
