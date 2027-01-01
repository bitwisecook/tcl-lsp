# What a procedure's first call finds after the file has moved commands.
proc report {label script} {
    puts [list $label [catch {uplevel 1 $script} result] $result]
}

# The file's own commands run one of its procedures, which replaces a builtin.
proc shadow {} {
    rename llength ::builtin_llength
    proc llength list {return "shadow [builtin_llength $list]"}
}
proc count list {llength $list}
set before [llength {a b c}]
shadow
puts [list before $before after [llength {a b c}] in_proc [count {a b}]]
proc unshadow {} {
    rename llength {}
    rename ::builtin_llength llength
}
unshadow
puts [list restored [llength {a b c}] [count {a b}]]

# Moved before the first call: the body belongs to the command, not the name.
proc first {} {return "first [lindex [info level 0] 0]"}
rename first second
report moved {second}
report old_name {first}
proc first {} {return "another first"}
report both {list [first] [second]}

# Across namespaces: the body resolves names where the command is now.
namespace eval a {
    variable v in_a
    proc helper {} {return "helper of a"}
    proc show {} {variable v; list $v [helper] [namespace current]}
}
namespace eval b {
    variable v in_b
    proc helper {} {return "helper of b"}
}
rename a::show b::show
report across {b::show}

# A helper defined, replaced and deleted between the definition and the call.
proc uses {} {list [helper2 1] [helper2 2]}
report undefined {uses}
proc helper2 x {return "one $x"}
report defined {uses}
proc helper2 x {return "two $x"}
report replaced {uses}
rename helper2 {}
report deleted {uses}

# An alias and an imported command whose target has not run yet.
proc target args {return "target $args"}
interp alias {} entry {} target x
report alias {entry y}
namespace eval lib {
    namespace export tool
    proc tool {} {return "tool in [namespace current]"}
}
namespace import lib::tool
report imported {tool}

# A procedure that defines and removes others while the file loads.
proc make names {
    foreach name $names {
        proc $name {} "return {made $name}"
    }
}
make {m1 m2}
report made {list [m1] [m2]}
proc drop {} {rename drop {}; return dropped}
report drop {drop}
report drop_again {drop}
