proc w {s} {uplevel 1 $s}
proc p {cmd} {
 catch [list $cmd {set b 1}]
 puts $b
}
p w
