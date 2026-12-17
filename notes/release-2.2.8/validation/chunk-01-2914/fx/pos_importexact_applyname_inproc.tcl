namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::decoy
apply {{n} {proc $n {args} {return obj}}} Make
proc run {} {
    set q [Make new]
    puts $absent
}
run
