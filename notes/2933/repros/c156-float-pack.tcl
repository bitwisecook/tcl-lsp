set maximum [expr {pow(2.0,128)-pow(2.0,104)}]
set boundary [expr {$maximum+pow(2.0,103)}]
set above [expr {$boundary+pow(2.0,75)}]
foreach {label value} [list max $maximum tie $boundary above $above overflow 1e300 negative -1e300] {
    binary scan [binary format f $value] H* hex
    puts [list $label $hex]
}
