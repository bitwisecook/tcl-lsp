# errorCode and -errorinfo of a cancel, default and custom result, plain and unwind
interp create c
interp alias c cx {} interp cancel c
interp alias c cu {} interp cancel -unwind c customU
foreach s {{cx; list a} {cu; list b} {proc p {} {cx; return x}; p}} {
  set code [catch {c eval $s} res opts]
  puts [list $s code $code res $res]
  puts [list ec [dict get $opts -errorcode] ::ec $::errorCode]
  puts [list ei [dict get $opts -errorinfo]]
  puts [list level [dict get $opts -level]]
}
