set path [file join [file dirname [info script]] undefined-c1.tcl]
set rc [catch {source -encoding cp1252 $path} value]
if {$rc} {
    puts [list $rc $value $::errorCode]
} else {
    binary scan [encoding convertto utf-8 $value] H* utf8
    puts [list $rc $utf8]
}
