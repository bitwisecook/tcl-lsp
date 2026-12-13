encoding system utf-8
set s 𝄞
set slice [string range $s 0 end]
puts [list [string equal $s $slice] [string compare $s $slice] [string length $slice]]
