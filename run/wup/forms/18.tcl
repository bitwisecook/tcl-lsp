proc p {cmd} {
 catch [linsert $cmd end {set b 1}]
 puts $b
}
p eval
