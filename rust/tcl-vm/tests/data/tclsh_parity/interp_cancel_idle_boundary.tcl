# cancel of an idle interp; next eval canceled, then later eval works; repeated cancel
if {[package vcompare [info tclversion] 8.6] < 0} {
    puts legacy
} else {
    interp create c
    puts [list cancel [catch {interp cancel c} r] $r]
    puts [list e1 [catch {c eval {list one}} r] $r $::errorCode]
    puts [list e2 [catch {c eval {list two}} r] $r]
    puts [list cancel2 [catch {interp cancel c} r] $r]
    puts [list cancel3 [catch {interp cancel c} r] $r]
    puts [list e3 [catch {c eval {list three}} r] $r]
    puts [list e4 [catch {c eval {list four}} r] $r]
    puts [list ucancel [catch {interp cancel -unwind c} r] $r]
    puts [list e5 [catch {c eval {list five}} r] $r $::errorCode]
    puts [list e6 [catch {c eval {list six}} r] $r]
    interp cancel c
    puts [list invokehidden [catch {interp invokehidden c set x 1} r] $r]
    puts [list alias-call [catch {c eval {set y 2}} r] $r]
}
