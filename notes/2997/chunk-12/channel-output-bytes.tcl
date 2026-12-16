set emoji [encoding convertfrom utf-8 [binary format H* f09f9880]]
foreach enc {cp1252 ebcdic ascii iso8859-1} {
    set path [file join [pwd] "output-$enc.bin"]
    set channel [open $path w]
    fconfigure $channel -encoding $enc
    if {[info tclversion] >= 9.0} {fconfigure $channel -profile tcl8}
    puts -nonewline $channel "a${emoji}b"
    close $channel
}
