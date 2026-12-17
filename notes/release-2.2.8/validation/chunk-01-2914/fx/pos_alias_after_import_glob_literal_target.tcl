namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Impl {args} {return obj}
interp alias {} Make {} ::Impl
proc run {} {Make new; puts $absent}
run
