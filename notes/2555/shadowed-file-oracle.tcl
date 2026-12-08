proc file {sub path} {return $path}
set raw [gets stdin]
set f [open [file normalize $raw] w]
puts "pids=[llength [pid $f]]"
close $f
