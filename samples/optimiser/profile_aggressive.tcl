# Sample Tcl code exercising all optimisation passes.
# Used to demonstrate what each profile produces.
# Run: tcl opt --profile PROFILE samples/optimiser/input.tcl
#      (PROFILE is one of readability / standard / full / aggressive; each
#      committed profile_*.tcl carries this header, so follow it with that
#      file's own profile to reproduce it.)

# --- Readability candidates (O111, O114, O115, O117, O120) ---

# O114: incr idiom
set count [llength $argv]
incr count
puts $count

# O117: string length check -> eq ""
proc is_empty {s} {
    if {$s eq ""} {
        return 1
    }
    return 0
}

# O120: eq/ne for string comparisons
proc greet {name} {
    if {$name eq "world"} {
        puts "Hello, world!"
    }
}

# O115: redundant nested expr, in a `return` body as in a branch condition.
proc double_expr {x} {
    return [expr {$x * 2}]
}

# --- Constant folding candidates (O100, O101, O102, O103, O110, O113, O116, O118) ---

proc add {a b} {
    return [expr {$a + $b}]
}

proc passthrough {x} {
    return $x
}

set timeout 30
set request_count [llength $argv]
set half 15
set threshold 40
set candidate [expr {$request_count + 3}]
set route 42

# O116: fold constant list
set colours {red green blue}

# O118: fold constant lindex
set second beta

# O113: strength reduction
proc square {r} {
    return [expr {$r ** 2}]
}

# --- Pattern recognition (O104, O119) ---

# O104: string build chain
proc build_banner {} {
    return {Hello World}
}

# O119: pack consecutive sets into lassign
proc init_vars {} {
    list 1 2 3
}

# --- Dead code elimination (O107, O108, O109, O112, O126) ---

# O109: dead store
set stale 2
puts 2

# O126: unused variable
set unused_var [clock seconds]

# O107 + O112: unreachable code + constant condition

puts always

# O108: aggressive DCE
set rolling 1
set rolling 5
puts 5

# --- Code motion (O106, O125, O127) ---

# O127: inline single-use variable
proc format_name {first last} {
    set full "$first $last"
    return $full
}

# --- Recursion transforms (O121, O122, O123) ---

# O122: every self-call is in tail position and passes one argument per
# parameter. See README.md for why it is left as written.
proc factorial {n {acc 1}} {
    if {$n <= 1} {
        return $acc
    }
    return [factorial [expr {$n - 1}] [expr {$n * $acc}]]
}

# O123: non-tail recursion hint (accumulator candidate)
proc sum_list {lst} {
    if {[llength $lst] == 0} {
        return 0
    }
    return [expr {[lindex $lst 0] + [sum_list [lrange $lst 1 end]]}]
}


# -------------
# optimised: 26 rewrite(s)
# O102  Forward literal load of 'rolling' from its single reaching definition
# O109  Eliminate dead store
# O112  Eliminate dead if (all conditions are always false)
# O102  Forward literal load of 'stale' from its single reaching definition
# O109  Eliminate dead store
# O102  Forward literal load of 'c' from its single reaching definition
# O102  Forward literal load of 'b' from its single reaching definition
# O102  Forward literal load of 'a' from its single reaching definition
# O109  Eliminate dead store
# O109  Eliminate dead store
# O109  Eliminate dead store
# O104  Fold write-only string build chain
# O104  Remove dead intermediate string write
# O104  Remove dead intermediate string write
# O118  Fold constant builtin command substitution
# O116  Fold constant builtin command substitution
# O103  Fold pure-proc call to '::passthrough' to its constant return
# O110  Simplify expression (instcombine)
# O101  Fold constant expression
# O101  Fold constant expression
# O115  Remove redundant nested expr
# O120  Use eq/ne for string comparison
# O117  Simplify string length zero-check
# O114  Use incr instead of set/expr
# O100  Fold return of constant variable
# O126  Remove unused variable assignment
