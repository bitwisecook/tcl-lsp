proc p {} {global n; if {[incr n] == 2} {error boom}}
set n 0
proc s {} {
  list [set z 1
p] [set z 1
p]
}
s
