set emoji [encoding convertfrom utf-8 [binary format H* f09f9880]]
set path [file join [pwd] out.bin]
foreach {label s} [list f0 [format %c 0xf0] emoji $emoji] {
    set f [open $path w]; fconfigure $f -encoding iso8859-1; puts -nonewline $f $s; close $f
    set f [open $path r]; fconfigure $f -translation binary; binary scan [read $f] H* h; close $f
    puts "$label [string length $s] $h"
}
