expr {6*7}
expr {9223372036854775807 + 1}
expr {2147483647 + 1}
expr {010 + 1}
expr {1.0/3}
expr {1e300*1e10}
expr {int(3.7)}
expr {wide(5)}
expr {abs(-17)}
expr {round(2.5)}
expr {0x1F + 0b101}
expr {7 % -3}
expr {-7 / 2}
expr {2**64}
expr {double(1)/7}
format %d 42
format %x 255
format %5.2f 3.14159
format %e 12345.678
format %g 0.0001234
format %s 1.5e3
string is integer 12
string is integer 0x10
string is double 1e5
string is wide 9223372036854775807
incr x 5
set tcl_precision 6; expr {1.0/3}
set tcl_precision 0; expr {1.0/3}
lindex {a b c d} 1+1
string range abcdef 1 end-1
