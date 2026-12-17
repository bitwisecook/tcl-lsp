namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
interp alias {} Mk {} set absent 1
Mk
puts $absent
