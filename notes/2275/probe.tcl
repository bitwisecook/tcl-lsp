proc t {label script} {
    set code [catch {uplevel #0 $script} res]
    puts "$label: $code [list $res]"
}
interp create child
t issue-alias {child alias foo list}
t issue-aliases {child aliases}
t issue-eval {child eval {foo x y}}
t interp-alias-describe {interp alias child foo}
t interp-aliases {interp aliases child}
t interp-aliases-top {interp aliases}
t child-alias-describe {child alias foo}
t child-alias-prefix {child alias bar list p q}
t child-eval-bar {child eval {bar r}}
t child-aliases-2 {lsort [child aliases]}
t child-alias-delete {child alias foo {}}
t child-aliases-3 {child aliases}
t child-eval-foo-gone {child eval {foo}}
t child-alias-describe-missing {child alias nosuch}
t child-alias-args {child alias}
t child-rename {child eval {rename bar baz}}
t child-aliases-renamed {child aliases}
t child-baz {child eval {baz s}}
