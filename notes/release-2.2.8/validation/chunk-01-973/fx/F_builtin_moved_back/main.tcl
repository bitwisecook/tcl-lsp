proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
rename lsort lsort_o
rename lsort_o lsort
mark 1 lsort; lsort {b a}
