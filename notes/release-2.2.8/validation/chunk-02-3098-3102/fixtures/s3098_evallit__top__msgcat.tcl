package require msgcat
namespace import ::msgcat::*
proc Make {} {eval {set ::absent 1}}
Make
puts $absent
