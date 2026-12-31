proc f x {}
oo::class create C {forward m f}
source [file join [file dirname [info script]] inc.tcl]
puts [[C new] m 1 2]
