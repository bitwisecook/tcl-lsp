set s string
foreach v {4294967296x 2147483648x -2147483649x 2147483647x 12x 99999999999999999999x 0x100000000g 0xffffffffg " 4294967296 x" 18446744073709551615x 010x 09 08x 4294967296.0 1e10} {
    set fv {}
    set f [$s is integer -failindex fv $v]
    set fv2 {}
    set f2 [$s is integer -strict -failindex fv2 $v]
    puts [list $v $f/$fv $f2/$fv2 [string is integer $v]]
}
