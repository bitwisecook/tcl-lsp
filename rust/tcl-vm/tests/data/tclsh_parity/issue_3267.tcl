# #3267: TclVM substitutes `${name}` in text whose `$` and braces were escaped
set a VALUE
puts "\$\{a\}"
puts "\$\{a\} b"
puts "x\$\{a"
puts \$\{a
