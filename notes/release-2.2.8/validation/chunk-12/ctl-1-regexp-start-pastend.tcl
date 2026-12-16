foreach s {5 4 10 -3 end end+1 end-1} { puts "regexp -start $s: [catch {regexp -start $s -indices {} abcd m; set m} r] $r" }
puts "regexp past-end b: [catch {regexp -start 10 b abcd} r] $r"
puts "regsub past-end: [catch {regsub -start 10 {} abcd X} r] $r"
puts "regsub -all past: [catch {regsub -all -start 4 {} abcd X} r] $r"
