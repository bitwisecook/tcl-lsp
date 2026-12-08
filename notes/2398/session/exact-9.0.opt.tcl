proc p {} { set x SHADOW; return $x }
puts [p]
proc string {args} { return SHADOW }
puts [p]


# -------------
# optimised: 1 rewrite(s)
# O103  Fold pure-proc call to '::string' to its constant return
