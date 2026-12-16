# plain cancel vs -unwind, triggered from parent through an alias during child eval
interp create c
proc doCancel {args} { interp cancel {*}$args c }
interp alias c doCancel {} doCancel
foreach mode {{} -unwind} {
  set code [catch {c eval [list apply {{mode} {
    set r [catch {doCancel {*}$mode; set x after-cancel} m]
    return [list inner $r $m]
  }} $mode]} res opts]
  puts [list mode $mode code $code res $res ec [expr {[dict exists $opts -errorcode] ? [dict get $opts -errorcode] : "-"}]]
  puts [list next [catch {c eval {list ok}} r] $r]
}
