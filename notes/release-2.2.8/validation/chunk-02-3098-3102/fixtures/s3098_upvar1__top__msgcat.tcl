package require msgcat
namespace import ::msgcat::*
proc Make {} {upvar 1 absent a; set a 1}
Make
puts $absent
