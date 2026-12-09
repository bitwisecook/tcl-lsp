proc ::tcl::binary::encode::base64 {s} {puts HIJACK; return H}
binary encode base64 abc
puts done
