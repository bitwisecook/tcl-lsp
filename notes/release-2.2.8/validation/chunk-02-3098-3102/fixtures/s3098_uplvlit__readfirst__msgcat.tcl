package require msgcat
namespace import ::msgcat::*
proc Make {} {uplevel 1 {set absent 1}}
puts $absent
Make
