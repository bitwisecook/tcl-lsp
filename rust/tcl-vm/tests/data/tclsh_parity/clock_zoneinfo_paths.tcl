# A script adds a directory of its own zone files to
# ::tcl::clock::ZoneinfoPaths, which 8.4 doesn't have.
if {[info tclversion] >= 8.5} {
    clock format 0
    puts [info exists ::tcl::clock::ZoneinfoPaths]
    set tmp /tmp
    if {[info exists env(TMPDIR)]} {set tmp $env(TMPDIR)}
    set dir [file join $tmp tcl-zones-[pid]]
    file mkdir [file join $dir Mine]
    # Version 2: one transition in 1970, and then a rule.
    set header [binary format a4a1x15IIIIII TZif 2 0 0 0 1 2 8]
    set types [binary format cIccIcca4a4 1 3000 0 0 3600 0 4 LMT MET]
    set data $header[binary format I 0]$types$header[binary format II 0 0]$types
    set f [open [file join $dir Mine Zone] w]
    fconfigure $f -translation binary
    puts -nonewline $f $data\nMET-1MEST,M3.5.0,M10.5.0/3\n
    close $f
    set code [catch {clock format 0 -timezone :Mine/Zone} result]
    puts $code:$result
    set ::tcl::clock::ZoneinfoPaths [linsert $::tcl::clock::ZoneinfoPaths 0 $dir]
    ::tcl::clock::ClearCaches
    foreach second {-1 0 1711846799 1711846800} {
        puts [clock format $second -timezone :Mine/Zone -format {%Y-%m-%d %T %z %Z}]
    }
    foreach zone {:Mine/None :../Mine/Zone} {
        set code [catch {clock format 0 -timezone $zone} result]
        puts $code:$result
    }
    puts [clock format 0 -timezone :Europe/Paris]
    file delete -force $dir
}
