proc ::tcl::binary::decode::hex {s} {puts HIJACK; return H}
proc f {} {binary decode hex 616263; return ok}
puts ok


# -------------
# optimised: 1 rewrite(s)
# O103  Fold pure-proc call to '::f' to its constant return
