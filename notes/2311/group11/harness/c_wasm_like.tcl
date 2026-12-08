# Evaluate the script at the global level as ::top would, then print the WASM runner's report shape.
set f [open [lindex $argv 0] r]; fconfigure $f -translation binary; set src [read $f]; close $f
set code [catch {uplevel #0 $src} result]
puts "--- code $code"
puts $result
