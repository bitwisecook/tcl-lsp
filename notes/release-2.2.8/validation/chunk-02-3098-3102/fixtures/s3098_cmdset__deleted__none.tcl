proc Make {} {set c set; $c ::absent 1}
rename Make {}
catch {Make}
puts $absent
