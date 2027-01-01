proc p {cmd} {
 catch [list $cmd 1 {set b 1}]
 puts $b
}
p if
