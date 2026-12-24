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

    interp create hidden
    interp hide hidden list hidden_list
    interp cancel -unwind hidden
    puts [list hidden1 [catch {interp invokehidden hidden hidden_list a} r] $r]
    puts [list hidden2 [catch {interp invokehidden hidden hidden_list b} r] $r]

    interp create p
    interp create {p c}
    interp cancel -unwind {p c} nested-cancel
    puts [list nested1 [catch {interp eval {p c} {list a}} r] $r]
    puts [list nested2 [catch {interp eval {p c} {list b}} r] $r]
    puts [list parent [catch {interp eval p {list c}} r] $r]
    puts [list nested3 [catch {interp eval {p c} {list d}} r] $r]
}
