proc p {} {
    set d {a 1}
    set r [catch {dict with d {set d {zz 9}; error boom}} msg]
    puts "r=$r msg=$msg d=$d"
    puts [expr {[dict size $d] + 1}]
}
p
