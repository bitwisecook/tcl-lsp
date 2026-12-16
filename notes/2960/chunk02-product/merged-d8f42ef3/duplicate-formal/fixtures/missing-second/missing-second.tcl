proc init {names names value} {
    foreach name $names {upvar $name cell; set cell $value}
}
proc p {} {
    init {first} {second} 1
    return $second
}
puts [p]
