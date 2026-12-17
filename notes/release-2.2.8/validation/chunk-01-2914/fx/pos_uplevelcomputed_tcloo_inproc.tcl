set s {set zz 1}
uplevel #0 $s
oo::class create Make {method m {} {return obj}}
proc run {} {
    set q [Make new]
    puts $absent
}
run
