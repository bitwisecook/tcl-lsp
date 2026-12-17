namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
if {[info exists env(HOME)]} {proc Make {args} {return obj}}
Make new
puts $absent
