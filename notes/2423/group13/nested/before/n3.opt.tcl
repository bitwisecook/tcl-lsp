proc ::tcl::binary::encode::base64 {s} {return HIJACK}
set x [binary encode base64 abc]
puts $x
