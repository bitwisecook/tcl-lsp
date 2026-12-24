proc get_color {level} {
    set color_key $level
    set color_map [dict create error red warning yellow info blue debug grey]
    if {[dict exists $color_map $color_key]} {
        set color [dict get $color_map $color_key]
    }
    return $color
}
