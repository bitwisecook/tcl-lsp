proc p {} {
    set d {a 1}
    dict unset d a
    puts "before=[dict size $d] $d"
    dict with d {set z 1}
    puts "after=[dict size $d] $d"
}
p
