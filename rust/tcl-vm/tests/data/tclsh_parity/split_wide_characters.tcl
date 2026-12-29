# `split` on and into characters outside the BMP: before 9.0 a separator is
# the UTF-16 units it is made of.
proc u s {encoding convertfrom utf-8 $s}
set A [u "\xf0\x9d\x84\x9e"]; set B [u "\xf0\x9d\x84\x9f"]; set C [u "\xf0\x9f\x98\x80"]
set a a${A}b${B}c${C}d
foreach set [list $A $B $C b$A $A$C] { set r [split $a $set]; set o {}; foreach p $r { set c {}; foreach x [split $p {}] {lappend c [format %x [scan $x %c]]}; lappend o $c }; puts "[llength $r] $o" }
