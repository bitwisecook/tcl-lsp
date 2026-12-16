# minimal: -unwind cancel of an idle child stays in force for later evals in C Tcl 8.6-9.1
if {[package vcompare [info tclversion] 8.6] < 0} {
    puts legacy
} else {
    interp create c
    interp cancel -unwind c
    puts [list 1 [catch {c eval {list a}} r] $r]
    puts [list 2 [catch {c eval {list b}} r] $r]
    interp create d
    interp cancel d
    puts [list d1 [catch {d eval {list a}} r] $r]
    puts [list d2 [catch {d eval {list b}} r] $r]
}
