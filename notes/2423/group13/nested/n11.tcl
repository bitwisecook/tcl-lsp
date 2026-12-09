namespace eval ::tcl::binary::encode {proc base64 {s} {puts HIJACK; return H}}
proc f {} {binary encode base64 abc; return ok}
puts [f]
