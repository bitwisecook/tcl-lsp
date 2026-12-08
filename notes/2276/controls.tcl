proc t {label script} {
    set code [catch {uplevel #0 $script} res]
    puts "$label: $code [list $res]"
}
interp create a
t nested {interp create {a x2}}
t nested-slaves {interp slaves a}
t top-slaves {lsort [interp slaves]}
t nested-exists {interp exists {a x2}}
t nested-eval {interp eval {a x2} {set v 5}}
t parent-sees {a eval {x2 eval {set v}}}
t space-name {interp create [list {a b}]}
t space-exists {interp exists [list {a b}]}
t space-slaves {lsort [interp slaves]}
t dup {interp create {a x2}}
t missing-parent {interp create {q r}}
t deep {interp create {a x2 y}}
t deep-exists {interp exists {a x2 y}}
t safe-nested {interp create -safe {a s}}
t safe-nested-issafe {interp issafe {a s}}
interp create -safe sp
t under-safe {interp create {sp k}}
t under-safe-issafe {interp issafe {sp k}}
t delete-nested {interp delete {a x2}}
t after-delete {interp slaves a}
t one-elem-list {interp create {{a}}}
t badlist {interp create "a \{"}
