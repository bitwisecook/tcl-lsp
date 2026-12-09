namespace eval ::tcl::binary::encode {proc base64 {s} {puts HIJACK; return H}}
proc f {} {binary encode base64 abc; return ok}
puts ok


# -------------
# optimised: 1 rewrite(s)
# O103  Fold pure-proc call to '::f' to its constant return
