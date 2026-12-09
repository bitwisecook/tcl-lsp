set emoji [encoding convertfrom utf-8 [binary format H* f09f9880]]
set path [file join [pwd] out.bin]
foreach enc {cp1252 ebcdic ascii iso8859-1} {
    set f [open $path w]
    fconfigure $f -encoding $enc
    if {[info tclversion] >= 9.0} { fconfigure $f -profile tcl8 }
    puts -nonewline $f "a${emoji}b"
    close $f
    set f [open $path r]; fconfigure $f -translation binary; binary scan [read $f] H* h; close $f
    puts "$enc $h"
}
