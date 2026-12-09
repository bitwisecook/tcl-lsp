set f [open out.txt w]; fconfigure $f -encoding cp1252; puts -nonewline $f "€é"; close $f
set f [open out.txt r]; fconfigure $f -translation binary; set b [read $f]; close $f
binary scan $b H* h; puts "binary-read $h len=[string length $b]"
set f [open out.txt r]; fconfigure $f -encoding iso8859-1; set b [read $f]; close $f
binary scan [encoding convertto utf-8 $b] H* h; puts "latin1-read $h"
set f [open out.txt r]; fconfigure $f -encoding cp1252; set b [read $f]; close $f
binary scan [encoding convertto utf-8 $b] H* h; puts "cp1252-read $h"
