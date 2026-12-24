# interp cancel with a result argument, with --, and bad arguments
if {[package vcompare [info tclversion] 8.6] < 0} {
    puts legacy
} else {
    interp create c
    foreach s {
      {interp cancel c custom-message}
      {interp cancel -unwind c "two words"}
      {interp cancel -- c dashdash}
      {interp cancel -unwind -- c both}
      {interp cancel c a b}
      {interp cancel nosuch}
      {interp cancel -bogus c}
    } {
      set code [catch $s r]
      set ec [expr {[info exists ::errorCode] ? $::errorCode : "-"}]
      set e [catch {c eval {list ok}} r2]
      puts [list $s => $code $r $ec | $e $r2 [expr {[info exists ::errorCode] ? $::errorCode : "-"}]]
    }
}
