proc answer {} {return GLOBAL}
namespace eval ops {
    proc wrapper {} {set x [answer]; return $x}
}
puts [ops::wrapper]
if {[lindex $argv 0]} {proc ops::answer {} {return LOCAL}}
puts [ops::wrapper]
