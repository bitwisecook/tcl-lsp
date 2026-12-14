load [file join [file dirname [info script]] storednul-[lindex $argv 0].so] Storednul
foreach {label text} [list empty {} ascii abc interior [format "a%cb" 0] multiple [format "%c%c%c%c" 0 233 0 0]] {
    puts [list $label [hex_string_rep $text]]
}
