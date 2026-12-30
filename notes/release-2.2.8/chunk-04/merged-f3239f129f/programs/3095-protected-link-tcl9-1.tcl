proc p {} {
set x [list puts clean]
set z [list puts clean]
upvar 0 x a
set ignored [catch {error stop; upvar 0 z a}]
set a [gets stdin]
eval $z
}
p
