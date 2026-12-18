proc p {} {
set k 1
set v x
set l {}
set d {}
set a(1) 0
set b 5
set n 3
expr {[unset -nocomplain a($k)] + 0}
}
p
