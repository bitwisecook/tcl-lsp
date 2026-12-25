# An empty name restores the encoding Tcl starts with, not the locale's.
puts [encoding system]
encoding system ascii
puts [encoding system]
encoding system {}
puts [encoding system]
encoding system iso8859-1
puts [encoding system]
