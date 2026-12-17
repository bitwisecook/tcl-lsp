set d [file dirname [info script]]
catch {source [file join $d none_such.tcl]}
namespace eval n {proc Make {args} {return obj}}
set q [n::Make new]
puts $absent
