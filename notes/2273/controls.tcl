proc t {label script} {
    set code [catch {uplevel #0 $script} res]
    puts "$label: $code [list $res]"
}
interp create a
a eval {interp create -safe b}
a eval {interp create c}
t exists-nested {interp exists {a b}}
t exists-direct {interp exists a}
t exists-empty {interp exists {}}
t exists-missing {interp exists {a z}}
t exists-deep-missing {interp exists {a b z}}
t exists-badlist {interp exists "a \{"}
t issafe-nested {interp issafe {a b}}
t issafe-nested-trusted {interp issafe {a c}}
t issafe-direct {interp issafe a}
t issafe-empty {interp issafe {}}
t issafe-missing {interp issafe {a z}}
t children-nested {interp children {a b}}
t children-a {lsort [interp children a]}
t children-missing {interp children {a z}}
t slaves-nested {interp slaves {a b}}
t slaves-a {lsort [interp slaves a]}
t slaves-missing {interp slaves {a z}}
t reclimit-nested {interp recursionlimit {a b}}
t reclimit-set {interp recursionlimit {a c} 77}
t reclimit-get {interp recursionlimit {a c}}
t reclimit-check {a eval {interp recursionlimit c}}
t reclimit-missing {interp recursionlimit {a z}}
t hidden-nested {lsort [interp hidden {a b}]}
t hidden-missing {interp hidden {a z}}
t hide-nested {interp hide {a c} list}
t hidden-after-hide {interp hidden {a c}}
t invokehidden-nested {interp invokehidden {a c} list x y}
t expose-nested {interp expose {a c} list}
t list-after-expose {interp eval {a c} {list p q}}
t hide-missing {interp hide {a z} list}
t invokehidden-missing {interp invokehidden {a z} list x}
t marktrusted-nested {interp marktrusted {a b}}
t issafe-after-mark {interp issafe {a b}}
t marktrusted-missing {interp marktrusted {a z}}
