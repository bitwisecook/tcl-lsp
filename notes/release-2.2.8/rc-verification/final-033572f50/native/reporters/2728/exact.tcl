oo::class create myclass {
    variable _globalOptions

    constructor {args} {
        set _globalOptions [list]
    }

    method globalOptions {} {
        return $_globalOptions
    }
}

set class [myclass new]

# The method reference is not detected
if {[llength [$class globalOptions]]} {
    puts "Global options"
}

# The method reference is detected
# $class globalOptions
