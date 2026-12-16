proc c217_call {label args} {
    set status [catch $args result]
    puts [list $label $status $result]
}
proc c217_quoted {name} {
    set n 40
    return [incr "$name"]
}
proc c217_array_key {key} {
    set a(k) 40
    return [incr a($key) 2]
}
proc c217_amount {name amount} {
    set n 40
    return [incr $name $amount]
}
proc c217_qualified {scope} {
    return [incr ${scope}::n]
}
proc c217_braced {} {
    set {$name} 40
    return [incr {$name}]
}
proc c217_escaped {} {
    set {$name} 40
    return [incr \$name]
}
proc c217_order_word {tag result} {
    lappend ::c217_order $tag
    return $result
}
proc c217_ordered {} {
    set n 40
    return [incr [c217_order_word target n] [c217_order_word amount 5]]
}
namespace eval ::c217_namespace {set n 40}
set ::c217_order {}
c217_call quoted c217_quoted n
c217_call array-key c217_array_key k
c217_call amount c217_amount n 200
c217_call qualified c217_qualified ::c217_namespace
c217_call braced c217_braced
c217_call escaped c217_escaped
c217_call ordered c217_ordered
puts [list order $::c217_order]
