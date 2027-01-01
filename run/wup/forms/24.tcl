proc p {} {
 catch [list [lindex eval 0] {set b 1}]
 puts $b
}
p
