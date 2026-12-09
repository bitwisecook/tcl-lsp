proc ::tcl::binary::decode::hex {s} {puts HIJACK; return H}
proc f {} {binary decode hex 616263; return ok}
puts [f]
