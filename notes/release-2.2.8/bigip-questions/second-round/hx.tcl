
binary scan "a\x20b" H* h; puts "HX1 $h"
binary scan a\x20b H* h; puts "HX2 $h"
binary scan [lindex {a\x20b} 0] H* h; puts "HX3 $h"
binary scan [subst {a\x20b}] H* h; puts "HX4 $h"
set s "\x0d\x0aContent-Length: 0\x0d\x0aAccept: x"; binary scan $s H* h; puts "HX5 [string length $s] $h"
binary scan "\x414243z" H* h; puts "HX6 $h"
binary scan "\x4z" H* h; puts "HX7 $h"
binary scan "\u00411" H* h; puts "HX8 $h"
binary scan "\1012" H* h; puts "HX9 $h"
puts "HXA [regexp {^\x61b$} ab] [regexp {^\x61$} a] [regexp "^\x61b$" ab] [string match "\x61b" ab] [string match {\x61b} ab]"
set e {"\x61b" eq "ab"}
puts "HXB [expr {"\x61b" eq "ab"}] [expr {"\x61bz" eq "abz"}]"
switch -- "ab" "\x61b" { puts "HXC yes" } default { puts "HXC no" }
