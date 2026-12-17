package require tcltest
namespace import ::tcltest::*
if {1} {proc Make {args} {return obj}}
proc run {} {
    set q [Make new]
    puts $absent
}
run
