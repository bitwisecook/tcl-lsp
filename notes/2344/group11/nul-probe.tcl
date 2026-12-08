set s "a\u0000b"
set t "a\0b"
set u [format a%cb 0]
puts [list len [string length $s] [string length $t] [string length $u]]
puts [list bytelength [string bytelength $s] [string bytelength $u]]
puts [list eq [string equal $s $t] [string equal $s $u] [expr {$s eq $u}]]
puts [list idx [scan [string index $s 1] %c] [string first \0 $s]]
puts [list map [string map [list \0 X] $s]]
binary scan $s H* hex; puts [list hex $hex]
binary scan [encoding convertto utf-8 $s] H* hex2; puts [list utf8 $hex2]
puts [list from [string length [encoding convertfrom utf-8 [binary format H* 610062]]]]
puts [list list [llength [list $s c]] [string length [lindex [list $s c] 0]]]
set d [dict create $s 1]; puts [list dict [dict exists $d $s] [dict get $d $s]]
puts [list sub [string length [subst {a\0b}]]]
puts [list rev [string length [string reverse $s]] [string equal [string reverse [string reverse $s]] $s]]
puts [list range [string length [string range $s 0 1]]]
puts [list repeat [string length [string repeat $s 2]]]
proc "p\0q" {} {return called}
puts [list proc [llength [info procs "p*"]] [catch {"p\0q"} r] $r]
set f [open nulout.bin wb]; puts -nonewline $f $s; close $f
set f [open nulout.bin rb]; set raw [read $f]; close $f; binary scan $raw H* fhex; puts [list file $fhex]
set f [open nulout.bin r]; fconfigure $f -encoding utf-8; set back [read $f]; close $f; puts [list back [string length $back] [string equal $back $s]]
file delete nulout.bin
puts -nonewline stdout "out:"; puts stdout $s
