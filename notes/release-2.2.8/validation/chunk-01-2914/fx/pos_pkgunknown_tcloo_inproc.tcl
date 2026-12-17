catch {package require NoSuchPkgXyz}
oo::class create Make {method m {} {return obj}}
proc run {} {
    set q [Make new]
    puts $absent
}
run
