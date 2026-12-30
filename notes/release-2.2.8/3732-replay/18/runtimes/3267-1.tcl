set a VALUE
puts "\$\{a\}"
puts "\$\{a\} b"
puts "x\$\{a"
puts \$\{a
proc p {} {set a V; puts "\$\{a\}"; puts "$a \$\{a\} \[x\]"; puts [string length "\$\{a\}"]; return "\$a$a"}
puts [p]
