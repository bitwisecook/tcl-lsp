proc p {} {
set x [gets stdin]
set y [list puts clean]
upvar 0 x a
eval "[upvar 0 y a]$a"
}
p
