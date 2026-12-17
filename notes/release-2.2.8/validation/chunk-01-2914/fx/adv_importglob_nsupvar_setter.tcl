namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
namespace eval n {proc Make {} {namespace upvar :: absent a; set a 1}}
n::Make
puts $absent
