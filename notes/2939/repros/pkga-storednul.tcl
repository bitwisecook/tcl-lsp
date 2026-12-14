if {[llength $argv]} {
    load [lindex $argv 0] Pkga
} else {
    load {} Pkga
}
foreach {label text} [list empty {} ascii abc interior [format "a%cb" 0] multiple [format "%c%c%c%c" 0 233 0 0]] {
    set joined [pkga_calc join $text $text]
    binary scan $joined H* bytes
    puts [list $label [pkga_eq $text $text] [pkga_eq $text $joined] $bytes]
}
