proc Make {} {set cmd {set ::absent 1}; {*}$cmd}
rename Make {}
catch {Make}
puts $absent
