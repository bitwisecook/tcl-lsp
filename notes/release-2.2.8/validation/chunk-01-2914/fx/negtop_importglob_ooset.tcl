namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
oo::class create Make {method m {} {uplevel #0 {set absent 1}}}
set o [Make new]
$o m
puts $absent
