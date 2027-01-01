oo::class create C {method a -private {} {return a}; method B -export {} {return B}; method c -unexport {} {return c}; method t {} {return [my a][my c]}}
set o [C new]; puts [$o B][$o t]
