set code [catch {source -encoding utf-8 surrogate-child.tcl} result]
if {$code} {
    puts [list $code $result]
} else {
    binary scan [encoding convertto utf-8 $text] H* hex
    puts [list $code $hex]
}
