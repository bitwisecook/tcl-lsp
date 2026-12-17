package require tcltest
namespace eval n {
    proc Make {args} {return obj}
    proc run {} {Make new; puts $absent}
    run
}
