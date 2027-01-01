proc p {cmd} {
 catch [concat $cmd {{set b 1}}]
 puts $b
}
p eval
