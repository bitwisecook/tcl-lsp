namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::decoy
namespace eval ns {}
proc ::ns::Make {args} {return obj}
proc run {} {
    set q [::ns::Make new]
    puts $absent
}
run
