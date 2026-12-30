proc q {v} {upvar 1 $v x; list 1}
proc p {} {
  set a [gets stdin]
  set r [if 1 {q a}]
  eval $a
}
p
