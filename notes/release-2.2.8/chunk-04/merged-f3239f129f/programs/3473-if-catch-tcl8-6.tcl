proc p {} {
if {[catch {gets stdin a}]} return
eval $a
}
p
