proc p {} {
    set n abc
    regsub b $n X r($n)
    puts [array names r]
}
puts [catch p r]$r
