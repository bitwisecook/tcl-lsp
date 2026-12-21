oo::class create C
interp alias {} noPrefix {} oo::define
noPrefix C method plain \
    {} \
    {return [info frame 0]}
interp alias {} fixedClass {} oo::define C
fixedClass method fixedClassBody \
    {} \
    {return [info frame 0]}
interp alias {} chained {} fixedClass method
chained chainedBody \
    {} \
    {return [info frame 0]}
interp alias {} allFixed {} chained fixedBody {} {return [info frame 0]}
allFixed
set body {return [info frame 0]}
fixedClass method dynamicBody {} $body
proc forward {method body} {oo::define C method $method {} $body}
interp alias {} indirect {} forward
indirect forwardedBody {return [info frame 0]}
C create object
foreach method {plain fixedClassBody chainedBody fixedBody dynamicBody forwardedBody} {
    set frame [object $method]
    puts [list $method [dict get $frame type] [dict get $frame line] [dict exists $frame file]]
}
