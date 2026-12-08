set g 1
namespace eval n {proc top {} {return local}}
proc enclosing {} {proc ::top {} {return global}}
enclosing
puts [list [n::top] [::top] $g]
