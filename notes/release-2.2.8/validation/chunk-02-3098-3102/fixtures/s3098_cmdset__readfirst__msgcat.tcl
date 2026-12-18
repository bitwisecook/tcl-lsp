package require msgcat
namespace import ::msgcat::*
proc Make {} {set c set; $c ::absent 1}
puts $absent
Make
