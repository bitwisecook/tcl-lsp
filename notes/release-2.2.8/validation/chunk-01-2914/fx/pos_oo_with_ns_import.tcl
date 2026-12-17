package require tcltest
namespace import ::tcltest::*
oo::class create C {method m {} {return obj}}
proc run {} {set o [C new]; $o m; puts $absent}
run
