package require tcltest
namespace import ::tcltest::*
namespace eval n {proc Make {args} {return obj}}
proc run {} {
    set q [n::Make new]
    puts $absent
}
run
