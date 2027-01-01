proc p {cmd} {
 if {[catch [list $cmd {set b 1}] m]} {return}
 puts $b
}
p eval
