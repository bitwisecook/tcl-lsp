proc q {v} {upvar 1 $v x; list 1}
proc p {} {
  set a(j) [gets stdin]
  catch {q a(j)}
  eval $a(j)
}
p
