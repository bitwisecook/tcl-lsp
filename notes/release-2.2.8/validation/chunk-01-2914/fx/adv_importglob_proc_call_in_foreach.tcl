namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Make {args} {return obj}
foreach i {1 2} {Make new}
puts $absent
