proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    set arr([incr x]) 1
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
