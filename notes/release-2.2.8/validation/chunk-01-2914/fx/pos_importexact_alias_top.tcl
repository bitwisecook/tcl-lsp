namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::decoy
proc Impl {args} {return obj}
interp alias {} Make {} Impl
set q [Make new]
puts $absent
