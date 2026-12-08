proc file {sub path} {return $path}
set raw [gets stdin]
set f [open [file normalize $raw] w]
close $f
