namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::decoy
proc Make {args} {return obj}
proc run {} {
    set q [Make new]
    puts $absent
}
run
