proc p {cmd} {
 catch "$cmd {set b 1}"
 puts $b
}
p eval
