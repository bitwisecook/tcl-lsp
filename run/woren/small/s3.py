"""An exported method of one object: python3 small/s3.py SERVER 8.6 (ALL=1 prints every rename)"""
import sys,os;sys.path.insert(0,os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','Zfresh')]
H='oo::class create C {\n method Hid {} {puts h}\n method go {} {puts g}\n}\n'
M='oo::class create M {method go {} {puts m; next}}\noo::define C mixin M\n'
add('plain',H+'set o [C new]\noo::objdefine $o {export Hid}\n$o Hid\n','Hid')
add('oneline',H+'set o [C new]\noo::objdefine $o export Hid\n$o Hid\n','Hid')
add('named',H+'C create o\noo::objdefine o {export Hid}\no Hid\n','Hid')
add('exportonly',H+'set o [C new]\noo::objdefine $o {export Hid}\nputs [llength [info object methods $o -all]]\n','Hid')
add('mixin',H+M+'set o [C new]\noo::objdefine $o {export Hid}\n$o Hid\n','Hid')
add('mixinclass',H+M+'oo::define C export Hid\nset o [C new]\n$o Hid\n','Hid')
add('mixinplain',H+M+'set o [C new]\n$o go\n','go')
add('two',H+'oo::class create A {method x {} {puts x}}\nset o [C new]\noo::objdefine $o {export Hid}\n$o Hid\nset o [A new]\nputs [info object class $o]\n','Hid')
add('twoplain',H+'oo::class create A {method x {} {puts x}}\nset o [C new]\n$o go\nset o [A new]\nputs [info object class $o]\n','go')
if __name__=='__main__':main()
