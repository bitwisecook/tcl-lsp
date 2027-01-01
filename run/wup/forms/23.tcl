proc p {cmd} {
 catch [list $cmd {set b 1}]
 puts $b
}
p {uplevel}
