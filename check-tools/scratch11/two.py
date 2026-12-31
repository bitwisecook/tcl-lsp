import sys;sys.path.insert(0,'/mnt/project-files/release-2.2.8/woren')
from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','zfresh')]
K='oo::class create Kid {\n method greet {} {puts hi}\n}\n'
add('saved',K+'rename Kid Saved\n[Saved new] greet\n','greet')
add('saved-var',K+'rename Kid Saved\nset o [Saved new]\n$o greet\n','greet')
add('saved-new',K+'rename Kid Saved\noo::class create Kid {\n method greet {} {puts other}\n}\n[Saved new] greet\n','greet')
add('saved-sub',K+'rename Kid Saved\noo::class create Kid {\n superclass Saved\n method more {} {my greet}\n}\n[Saved new] greet\n[Kid new] more\n','greet')
add('cls',K+'set o [Kid new]\n[[info object class $o] new] greet\n','greet')
add('cls2',K+'set o [Kid new]\n$o greet\nputs [[info object class $o] name]\n'.replace('puts [[info object class $o] name]','puts [info object class $o]'),'greet')
main()
