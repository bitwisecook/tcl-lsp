proc q {v} {upvar 1 $v x; list 1}
proc p {} {
  set a(j) [gets stdin]
  set r [catch {q a(j)}]
  eval $a(j)
}
p
