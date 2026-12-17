namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Make {args} {return obj}
Make new
puts $absent
set c Make
$c new
