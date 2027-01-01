proc p {cmd} {
 eval [list $cmd {set b 1}]
 puts $b
}
p eval
