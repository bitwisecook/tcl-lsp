proc answer {} {return GLOBAL}
namespace eval ops {
    proc wrapper {} {set x LOCAL; return $x}
}
puts LOCAL
if {[lindex $argv 0]} {proc ops::answer {} {return LOCAL}}
puts LOCAL


# -------------
# optimised: 3 rewrite(s)
# O103  Fold pure-proc call to '::ops::answer' to its constant return
# O103  Fold pure-proc call to '::ops::wrapper' to its constant return
# O103  Fold pure-proc call to '::ops::wrapper' to its constant return
