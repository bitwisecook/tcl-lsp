set emoji [encoding convertfrom utf-8 [binary format H* f09f9880]]
set path [file join [pwd] out.bin]
foreach enc {binary iso8859-1 cp1252 unicode} {
    set f [open $path w]; fconfigure $f -encoding $enc; puts -nonewline $f "a${emoji}b"; close $f
    set f [open $path r]; fconfigure $f -translation binary; set d [read $f]; close $f
    binary scan $d H* h
    puts "$enc [file size $path] $h"
}
