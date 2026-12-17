namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
if {1} {proc Make {args} {return obj}}
proc run {} {
    set q [Make new]
    puts $absent
}
run
