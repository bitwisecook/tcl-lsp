set a "abc"; set b [string range "xabcx" 1 3]
puts "eq [string equal $a $b] cmp [string compare $a $b] [string compare $b $a] [string compare -length 2 $a $b]"
puts "range eq [string equal abc [string range abc 0 end]] cmp [string compare abc [string range abc 0 end]]"
puts "[string compare a b] [string compare b a] [string equal -nocase ABC [string range abc 0 end]]"
