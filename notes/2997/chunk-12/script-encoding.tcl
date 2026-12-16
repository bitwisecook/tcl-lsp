set text é
binary scan [encoding convertto utf-8 $text] H* hex
puts [list [encoding system] [string length $text] $hex]
