foreach spec {%.*d %.*x %.*i %.*hd %.*ld %-+08.*ld %#+08.*x %.*f %.*g %.*s %03.*s %.*c} {
    puts [list $spec [format $spec -2 0]]
}
puts [list control [format %.*d 0 0] [format %.*x 1 0] [format %.*s 1 text]]
puts [list refused [catch {format %.*d -1 word} value] $value]
