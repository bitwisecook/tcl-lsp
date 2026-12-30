# O129: Fold constant string command
#
# `string length`, `string map` and `string tolower` of literal words have one
# possible value, so the optimiser writes the value in place of the call.
#
# Expected: tclsh runs without error, both lines of a pair are the same.

# Before (O129)
set size [string length "hello"]
puts "string length: $size"
set text [string map {a 1 b 2} "abc"]
puts "string map:    $text"

# After
set size 5
puts "literal:       $size"
set text 12c
puts "literal:       $text"

puts "O129 test complete"
