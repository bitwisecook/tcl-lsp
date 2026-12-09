proc ::tcl::binary::encode::mycustom {s} {return HIJACK}
puts [binary encode base64 abc]
