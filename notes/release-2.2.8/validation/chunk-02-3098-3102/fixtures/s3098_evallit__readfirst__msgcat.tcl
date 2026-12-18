package require msgcat
namespace import ::msgcat::*
proc Make {} {eval {set ::absent 1}}
puts $absent
Make
