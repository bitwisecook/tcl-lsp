namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Make {args} {return obj}
catch {Make new}
puts $absent
